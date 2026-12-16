//! Pure reducer for Spotify-style LAN Connect (`core/src/connect/`).
//!
//! Owns [`ConnectView`], tracks discovered peers, manages PIN pairing vs account-key auth,
//! translates local playback state into [`RemoteState`] updates, and implements Spotify-style
//! playback transfer and remote control routing without performing any IO directly.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::api::Track;
use crate::connect::auth::{account_fingerprint, derive_account_key, generate_pin, now_unix_ms};
use crate::connect::discovery::{DiscoveredPeer, default_device_name};
use crate::connect::link::{AccountSecret, ConnectOp, Event};
use crate::connect::protocol::{
    ControlCommand, DeviceKind, MAX_TRANSFER_QUEUE, QUEUE_HEAD_LIMIT, RemoteState,
};
use crate::deep_link::{now_epoch_ms, resolve_deep_seek};
use crate::effect::Effect;
use crate::player::{Clock, PlaybackState, Repeat, seek};
use crate::state::playback::{PlaybackCmd, PlaybackView};
use crate::state::social::Account;

const EVENTS: usize = 32;

/// Commands sent by frontends (or tests) to the Connect domain.
#[derive(Debug, Clone)]
pub enum ConnectCmd {
    /// Selects a discovered device on the LAN:
    /// - If local playback has a queue, transfers playback to that device and switches to controlling it.
    /// - Otherwise, connects to control what is currently playing on that device.
    SelectDevice { id: Uuid, pin: Option<String> },
    /// Submits the 6-digit PIN requested for a signed-out target.
    SubmitPin { id: Uuid, pin: String },
    /// Cancels an active PIN pairing prompt.
    CancelPin,
    /// Rotates the local 6-digit pairing PIN (signed-out mode).
    RegeneratePin,
    /// Returns playback control to this device (pulling remote playback back if active).
    ReturnToThisDevice,
    /// Disconnects from the remote target without transferring playback back.
    Disconnect,
    /// Triggers a fresh mDNS browse on the LAN.
    Refresh,
    /// Starts the LAN server/discovery explicitly (used by loopback tests with `mdns: false`).
    Start { bind_addr: SocketAddr, mdns: bool, device_name: Option<String> },
    /// Connects directly to a peer address without mDNS (used by loopback tests or direct IP).
    ConnectDirect {
        id: Uuid,
        name: String,
        kind: DeviceKind,
        addr: SocketAddr,
        pin: Option<String>,
        transfer: bool,
    },
}

/// Information about this device advertised on the LAN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThisDevice {
    pub id: Uuid,
    pub name: String,
    pub kind: DeviceKind,
    pub port: Option<u16>,
    /// Present only when signed out, shown in the Connect UI for out-of-band pairing.
    pub pin: Option<String>,
}

impl Default for ThisDevice {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: default_device_name(),
            kind: DeviceKind::current(),
            port: None,
            pin: generate_pin(),
        }
    }
}

/// A peer device visible in the Connect panel/sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectDevice {
    pub id: Uuid,
    pub name: String,
    pub kind: DeviceKind,
    pub addr: SocketAddr,
    pub same_account: bool,
    pub requires_pin: bool,
    pub connected: bool,
}

/// Active remote playback state when this device is controlling another device.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteTarget {
    pub id: Uuid,
    pub name: String,
    pub kind: DeviceKind,
    pub track: Option<Track>,
    pub clock: Clock,
    pub playing: bool,
    pub loading: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub queue_index: Option<usize>,
    pub queue_len: usize,
    pub queue_head: Arc<[Track]>,
}

/// Pending 6-digit PIN pairing dialog state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinPrompt {
    pub device_id: Uuid,
    pub device_name: String,
    pub error: Option<String>,
    pub locked: bool,
}

/// User-facing events emitted by Connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectEvent {
    Transferred { to: String },
    ReceivedTransfer,
    Disconnected(String),
    Error(String),
}

impl ConnectEvent {
    pub fn message(&self) -> String {
        match self {
            Self::Transferred { to } => format!("Riproduzione trasferita su {to}"),
            Self::ReceivedTransfer => "Riproduzione trasferita su questo dispositivo".into(),
            Self::Disconnected(reason) | Self::Error(reason) => reason.clone(),
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectRaised {
    pub seq: u64,
    pub event: ConnectEvent,
}

/// Immutable view of the Connect domain published in [`Snapshot`](crate::Snapshot).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConnectView {
    pub active: bool,
    pub this_device: ThisDevice,
    pub devices: Arc<[ConnectDevice]>,
    pub connecting_to: Option<Uuid>,
    pub pin_prompt: Option<PinPrompt>,
    pub target: Option<RemoteTarget>,
    pub controlled_by: Option<String>,
    pub events: Arc<VecDeque<ConnectRaised>>,
}

impl ConnectView {
    pub fn is_controlling_remote(&self) -> bool {
        self.target.is_some()
    }
}

#[derive(Debug, Clone)]
struct PendingConnect {
    peer_id: Uuid,
    addr: SocketAddr,
    name: String,
    kind: DeviceKind,
    transfer: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct PublishedSignature {
    track_id: Option<Uuid>,
    playing: bool,
    loading: bool,
    volume_bits: u32,
    muted: bool,
    shuffle: bool,
    repeat: Repeat,
    queue_index: Option<usize>,
    queue_len: usize,
    seeks: u64,
    started: u64,
    pos_ms: u64,
}

#[derive(Debug)]
pub(crate) struct Connect {
    pub(crate) view: Arc<ConnectView>,
    auto_start: bool,
    started: bool,
    account: Option<AccountSecret>,
    pin: String,
    peers: HashMap<Uuid, DiscoveredPeer>,
    controllers: HashMap<Uuid, String>,
    pending: Option<PendingConnect>,
    awaiting_handoff: bool,
    playback_cmds: Vec<PlaybackCmd>,
    last_published: Option<PublishedSignature>,
    event_seq: u64,
}

impl Default for Connect {
    fn default() -> Self {
        Self::new(false)
    }
}

/// The PIN the Connect UI shows: none when the OS gave no randomness (the link then refuses pairing).
fn shown_pin(pin: &str) -> Option<String> {
    (!pin.is_empty()).then(|| pin.to_owned())
}

impl Connect {
    pub(crate) fn new(auto_start: bool) -> Self {
        let pin = generate_pin().unwrap_or_default();
        let this_device = ThisDevice {
            id: Uuid::new_v4(),
            name: default_device_name(),
            kind: DeviceKind::current(),
            port: None,
            pin: shown_pin(&pin),
        };
        let view = Arc::new(ConnectView {
            active: false,
            this_device,
            devices: Arc::from([]),
            connecting_to: None,
            pin_prompt: None,
            target: None,
            controlled_by: None,
            events: Arc::default(),
        });
        Self {
            view,
            auto_start,
            started: false,
            account: None,
            pin,
            peers: HashMap::new(),
            controllers: HashMap::new(),
            pending: None,
            awaiting_handoff: false,
            playback_cmds: Vec::new(),
            last_published: None,
            event_seq: 0,
        }
    }

    pub(crate) fn start_if_auto(&mut self, effects: &mut Vec<Effect>) {
        if self.auto_start && !self.started {
            let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0);
            self.start_server(bind_addr, true, None, effects);
        }
    }

    pub(crate) fn close(&mut self, effects: &mut Vec<Effect>) {
        if self.started {
            self.started = false;
            effects.push(Effect::Connect(ConnectOp::Stop));
        }
    }

    pub(crate) fn take_playback(&mut self) -> Vec<PlaybackCmd> {
        std::mem::take(&mut self.playback_cmds)
    }

    /// Updates Connect's account identity when Clerk sign-in/sign-out changes.
    pub(crate) fn set_account(&mut self, account: &Account, effects: &mut Vec<Effect>) {
        let next = match account {
            Account::SignedIn(me) => Some(AccountSecret {
                fingerprint: account_fingerprint(&me.user_id),
                key: derive_account_key(&me.user_id),
            }),
            _ => None,
        };
        if self.account == next {
            return;
        }
        self.account = next.clone();
        if self.account.is_none() {
            self.pin = generate_pin().unwrap_or_default();
        }
        let next_pin_view = if self.account.is_none() { shown_pin(&self.pin) } else { None };
        let name = self.view.this_device.name.clone();
        if self.view.this_device.pin != next_pin_view {
            Arc::make_mut(&mut self.view).this_device.pin = next_pin_view;
        }
        self.rebuild_devices();
        if self.started {
            effects.push(Effect::Connect(ConnectOp::SetIdentity {
                device_name: name,
                account: next,
                pin: self.pin.clone(),
            }));
        }
    }

    /// Applies a [`ConnectCmd`] using the current local [`PlaybackView`].
    pub(crate) fn apply(&mut self, command: ConnectCmd, playback: &PlaybackView, effects: &mut Vec<Effect>) {
        match command {
            ConnectCmd::Start { bind_addr, mdns, device_name } => {
                self.start_server(bind_addr, mdns, device_name, effects);
            }
            ConnectCmd::SelectDevice { id, pin } => {
                let Some(peer) = self.peers.get(&id).cloned() else { return };
                if self.view.target.as_ref().is_some_and(|t| t.id == id) {
                    return;
                }
                let transfer = !playback.queue.is_empty() && self.view.target.is_none();
                self.begin_connect(
                    PendingConnect {
                        peer_id: peer.id,
                        addr: peer.addr,
                        name: peer.name,
                        kind: peer.kind,
                        transfer,
                    },
                    peer.requires_pin,
                    peer.account_fp.as_deref(),
                    pin,
                    effects,
                );
            }
            ConnectCmd::ConnectDirect { id, name, kind, addr, pin, transfer } => {
                let requires_pin = pin.is_some() || self.account.is_none();
                let same_fp = self.account.as_ref().map(|a| a.fingerprint.clone());
                self.begin_connect(
                    PendingConnect { peer_id: id, addr, name, kind, transfer },
                    requires_pin,
                    same_fp.as_deref(),
                    pin,
                    effects,
                );
            }
            ConnectCmd::SubmitPin { id, pin } => {
                let cleaned: String = pin.chars().filter(char::is_ascii_digit).collect();
                if cleaned.len() != 6 {
                    if let Some(prompt) = &mut Arc::make_mut(&mut self.view).pin_prompt
                        && prompt.device_id == id
                    {
                        prompt.error = Some("Inserisci un PIN di 6 cifre".into());
                    }
                    return;
                }
                let pending = match self.pending.clone() {
                    Some(p) if p.peer_id == id => p,
                    _ => match self.peers.get(&id).cloned() {
                        Some(peer) => PendingConnect {
                            peer_id: peer.id,
                            addr: peer.addr,
                            name: peer.name,
                            kind: peer.kind,
                            transfer: !playback.queue.is_empty() && self.view.target.is_none(),
                        },
                        None => return,
                    },
                };
                self.pending = Some(pending.clone());
                let view = Arc::make_mut(&mut self.view);
                view.connecting_to = Some(id);
                if let Some(prompt) = &mut view.pin_prompt {
                    prompt.error = None;
                }
                effects.push(Effect::Connect(ConnectOp::Connect {
                    peer_id: pending.peer_id,
                    addr: pending.addr,
                    device_name: pending.name,
                    device_kind: pending.kind,
                    pin: Some(cleaned),
                }));
            }
            ConnectCmd::CancelPin => {
                self.pending = None;
                let view = Arc::make_mut(&mut self.view);
                view.pin_prompt = None;
                view.connecting_to = None;
            }
            ConnectCmd::RegeneratePin => {
                self.pin = generate_pin().unwrap_or_default();
                if self.account.is_none() {
                    Arc::make_mut(&mut self.view).this_device.pin = shown_pin(&self.pin);
                    if self.started {
                        effects.push(Effect::Connect(ConnectOp::SetIdentity {
                            device_name: self.view.this_device.name.clone(),
                            account: None,
                            pin: self.pin.clone(),
                        }));
                    }
                }
            }
            ConnectCmd::ReturnToThisDevice => {
                let Some(target) = self.view.target.clone() else { return };
                if target.track.is_some() {
                    self.awaiting_handoff = true;
                    effects.push(Effect::Connect(ConnectOp::SendCommand(ControlCommand::PullTransfer)));
                } else {
                    self.clear_target();
                    effects.push(Effect::Connect(ConnectOp::Disconnect));
                }
            }
            ConnectCmd::Disconnect => {
                if self.view.target.is_some() || self.view.connecting_to.is_some() {
                    self.clear_target();
                    effects.push(Effect::Connect(ConnectOp::Disconnect));
                }
            }
            ConnectCmd::Refresh => {
                if self.started {
                    effects.push(Effect::Connect(ConnectOp::RefreshDiscovery));
                }
            }
        }
    }

    /// Routes local `PlaybackCmd` to the controlled remote device when active.
    /// Returns `true` if the command was consumed by Connect and should not run locally.
    pub(crate) fn route_playback(&self, cmd: &PlaybackCmd, now: Instant, effects: &mut Vec<Effect>) -> bool {
        let Some(target) = &self.view.target else { return false };
        let remote_cmd = match cmd {
            PlaybackCmd::Toggle => ControlCommand::Toggle,
            PlaybackCmd::Pause => ControlCommand::Pause,
            PlaybackCmd::Resume => ControlCommand::Play,
            PlaybackCmd::Next => ControlCommand::Next,
            PlaybackCmd::Previous => ControlCommand::Prev,
            PlaybackCmd::SeekTo(pos) => {
                ControlCommand::Seek { position_ms: u64::try_from(pos.as_millis()).unwrap_or(u64::MAX) }
            }
            PlaybackCmd::SeekBy(delta) => {
                let dur = target.track.as_ref().map(Track::duration);
                let pos = seek::seek_by(target.clock.at(now), *delta, dur);
                ControlCommand::Seek { position_ms: u64::try_from(pos.as_millis()).unwrap_or(u64::MAX) }
            }
            PlaybackCmd::SeekFraction(fraction) => {
                let dur = target.track.as_ref().map_or(Duration::ZERO, Track::duration);
                let pos = seek::seek_fraction(*fraction, dur);
                ControlCommand::Seek { position_ms: u64::try_from(pos.as_millis()).unwrap_or(u64::MAX) }
            }
            PlaybackCmd::Volume(level) => ControlCommand::SetVolume { volume: *level },
            PlaybackCmd::ToggleMute => ControlCommand::SetMuted { muted: !target.muted },
            PlaybackCmd::ToggleShuffle => ControlCommand::ToggleShuffle,
            PlaybackCmd::CycleRepeat => ControlCommand::CycleRepeat,
            PlaybackCmd::PlayAt(index) => ControlCommand::PlayListAt { index: *index },
            PlaybackCmd::Play { tracks, start } => ControlCommand::Transfer {
                tracks: tracks.iter().take(MAX_TRANSFER_QUEUE).cloned().collect(),
                index: *start,
                position_ms: 0,
                playing: true,
            },
            PlaybackCmd::PlayFrom { track, seek } => ControlCommand::Transfer {
                tracks: vec![(**track).clone()],
                index: 0,
                position_ms: u64::try_from(
                    resolve_deep_seek(*seek, now_epoch_ms(), track.duration_ms).as_millis(),
                )
                .unwrap_or(u64::MAX),
                playing: true,
            },
            PlaybackCmd::ShufflePlay(tracks) => ControlCommand::Transfer {
                tracks: tracks.iter().take(MAX_TRANSFER_QUEUE).cloned().collect(),
                index: 0,
                position_ms: 0,
                playing: true,
            },
            PlaybackCmd::Save => return true,
            _ => return false,
        };
        effects.push(Effect::Connect(ConnectOp::SendCommand(remote_cmd)));
        true
    }

    /// Processes an [`Event`] from the Connect network/mDNS thread.
    pub(crate) fn event(
        &mut self,
        event: Event,
        playback: &PlaybackView,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        match event {
            Event::Listening { port } => {
                let view = Arc::make_mut(&mut self.view);
                view.active = port != 0;
                view.this_device.port = (port != 0).then_some(port);
                self.last_published = None;
            }
            Event::ListenFailed(msg) => {
                self.raise(ConnectEvent::Error(msg));
            }
            Event::PeerUp(peer) => {
                self.peers.insert(peer.id, peer);
                self.rebuild_devices();
            }
            Event::PeerDown(id) => {
                if self.peers.remove(&id).is_some() {
                    self.rebuild_devices();
                }
            }
            Event::PinRotated(new_pin) => {
                self.pin = new_pin;
                if self.account.is_none() {
                    Arc::make_mut(&mut self.view).this_device.pin = shown_pin(&self.pin);
                }
            }
            Event::ControllerAttached { client_id, client_name } => {
                self.controllers.insert(client_id, client_name);
                self.refresh_controlled_by();
            }
            Event::ControllerDetached { client_id } => {
                if self.controllers.remove(&client_id).is_some() {
                    self.refresh_controlled_by();
                }
            }
            Event::IncomingCommand { client_id, command } => {
                self.apply_incoming_command(client_id, command, playback, now, effects);
            }
            Event::Connected { peer_id, device_name, device_kind } => {
                let pending = self.pending.take().filter(|p| p.peer_id == peer_id);
                let transfer = pending.as_ref().is_some_and(|p| p.transfer);
                let view = Arc::make_mut(&mut self.view);
                view.connecting_to = None;
                view.pin_prompt = None;
                view.target = Some(RemoteTarget {
                    id: peer_id,
                    name: device_name.clone(),
                    kind: device_kind,
                    track: None,
                    clock: Clock::paused(Duration::ZERO, now),
                    playing: false,
                    loading: false,
                    volume: 1.0,
                    muted: false,
                    shuffle: false,
                    repeat: Repeat::Off,
                    queue_index: None,
                    queue_len: 0,
                    queue_head: Arc::from([]),
                });
                self.rebuild_devices();
                if transfer && !playback.queue.is_empty() {
                    let tracks: Vec<Track> =
                        playback.queue.entries().take(MAX_TRANSFER_QUEUE).map(|(_, t)| t.clone()).collect();
                    let index = playback.queue.position().unwrap_or(0).min(tracks.len().saturating_sub(1));
                    let pos_ms = u64::try_from(playback.clock.at(now).as_millis()).unwrap_or(0);
                    effects.push(Effect::Connect(ConnectOp::SendCommand(ControlCommand::Transfer {
                        tracks,
                        index,
                        position_ms: pos_ms,
                        playing: true,
                    })));
                    self.playback_cmds.push(PlaybackCmd::Pause);
                    self.raise(ConnectEvent::Transferred { to: device_name });
                }
            }
            Event::PinRequired { peer_id, device_name, reason, locked } => {
                let view = Arc::make_mut(&mut self.view);
                view.connecting_to = None;
                view.pin_prompt = Some(PinPrompt { device_id: peer_id, device_name, error: reason, locked });
            }
            Event::ConnectionFailed { peer_id, reason } => {
                if self.pending.as_ref().is_some_and(|p| p.peer_id == peer_id) {
                    self.pending = None;
                }
                let view = Arc::make_mut(&mut self.view);
                view.connecting_to = None;
                view.pin_prompt = None;
                self.raise(ConnectEvent::Error(reason));
            }
            Event::RemoteState(state) => {
                let state = *state;
                let Some(target) = &mut Arc::make_mut(&mut self.view).target else { return };
                if target.id != state.device_id {
                    return;
                }
                let pos = Duration::from_millis(state.position_ms);
                let clock = if state.playing { Clock::running(pos, now) } else { Clock::paused(pos, now) };
                target.name = state.device_name;
                target.kind = state.device_kind;
                target.track = state.track;
                target.clock = clock;
                target.playing = state.playing;
                target.loading = state.loading;
                target.volume = state.volume;
                target.muted = state.muted;
                target.shuffle = state.shuffle;
                target.repeat = state.repeat;
                target.queue_index = state.queue_index;
                target.queue_len = state.queue_len;
                target.queue_head = Arc::from(state.queue_head);
            }
            Event::TransferHandoff { tracks, index, position_ms, playing } => {
                if !self.awaiting_handoff {
                    return;
                }
                self.awaiting_handoff = false;
                if !tracks.is_empty() {
                    self.playback_cmds.push(PlaybackCmd::TransferIn {
                        tracks,
                        index,
                        position: Duration::from_millis(position_ms),
                        playing,
                    });
                    self.raise(ConnectEvent::ReceivedTransfer);
                }
                self.clear_target();
                effects.push(Effect::Connect(ConnectOp::SendCommand(ControlCommand::Pause)));
                effects.push(Effect::Connect(ConnectOp::Disconnect));
            }
            Event::Disconnected { peer_id, reason } => {
                if self.view.target.as_ref().is_some_and(|t| t.id == peer_id) {
                    self.clear_target();
                    if let Some(reason) = reason {
                        self.raise(ConnectEvent::Disconnected(reason));
                    }
                }
            }
        }
    }

    /// Publishes local playback state to connected LAN controllers whenever it changed.
    pub(crate) fn publish_local(&mut self, playback: &PlaybackView, now: Instant, effects: &mut Vec<Effect>) {
        if !self.started || self.view.this_device.port.is_none() {
            return;
        }
        let pos_ms = u64::try_from(playback.clock.at(now).as_millis()).unwrap_or(0);
        let playing = playback.is_playing();
        let loading = matches!(playback.state, PlaybackState::Loading { .. });
        let sig = PublishedSignature {
            track_id: playback.queue.current().map(|t| t.id),
            playing,
            loading,
            volume_bits: playback.volume.to_bits(),
            muted: playback.muted,
            shuffle: playback.queue.shuffle(),
            repeat: playback.queue.repeat(),
            queue_index: playback.queue.position(),
            queue_len: playback.queue.len(),
            seeks: playback.seeks,
            started: playback.started,
            pos_ms: if playing { 0 } else { pos_ms },
        };
        if self.last_published.as_ref() == Some(&sig) {
            return;
        }
        self.last_published = Some(sig);

        let queue_head: Vec<Track> = {
            let start = playback.queue.position().unwrap_or(0);
            playback.queue.entries().skip(start).take(QUEUE_HEAD_LIMIT).map(|(_, t)| t.clone()).collect()
        };
        let state = RemoteState {
            device_id: self.view.this_device.id,
            device_name: self.view.this_device.name.clone(),
            device_kind: self.view.this_device.kind,
            track: playback.queue.current().cloned(),
            position_ms: pos_ms,
            playing,
            loading,
            volume: playback.volume,
            muted: playback.muted,
            shuffle: playback.queue.shuffle(),
            repeat: playback.queue.repeat(),
            queue_index: playback.queue.position(),
            queue_len: playback.queue.len(),
            queue_head,
            captured_at_ms: now_unix_ms(),
        };
        effects.push(Effect::Connect(ConnectOp::PublishState(Box::new(state))));
    }

    fn start_server(
        &mut self,
        bind_addr: SocketAddr,
        mdns: bool,
        device_name: Option<String>,
        effects: &mut Vec<Effect>,
    ) {
        self.started = true;
        if let Some(name) = device_name {
            Arc::make_mut(&mut self.view).this_device.name = name;
        }
        let this = &self.view.this_device;
        effects.push(Effect::Connect(ConnectOp::Start {
            device_id: this.id,
            device_name: this.name.clone(),
            device_kind: this.kind,
            bind_addr,
            mdns,
            account: self.account.clone(),
            pin: self.pin.clone(),
        }));
    }

    fn begin_connect(
        &mut self,
        pending: PendingConnect,
        requires_pin: bool,
        peer_fp: Option<&str>,
        pin: Option<String>,
        effects: &mut Vec<Effect>,
    ) {
        let same_account =
            self.account.as_ref().is_some_and(|a| peer_fp.is_some_and(|fp| fp == a.fingerprint));
        if pin.is_none() && (requires_pin || !same_account) {
            self.pending = Some(pending.clone());
            let view = Arc::make_mut(&mut self.view);
            view.connecting_to = None;
            view.pin_prompt = Some(PinPrompt {
                device_id: pending.peer_id,
                device_name: pending.name,
                error: None,
                locked: false,
            });
            return;
        }
        self.pending = Some(pending.clone());
        let view = Arc::make_mut(&mut self.view);
        view.pin_prompt = None;
        view.connecting_to = Some(pending.peer_id);
        effects.push(Effect::Connect(ConnectOp::Connect {
            peer_id: pending.peer_id,
            addr: pending.addr,
            device_name: pending.name,
            device_kind: pending.kind,
            pin,
        }));
    }

    fn apply_incoming_command(
        &mut self,
        client_id: Uuid,
        command: ControlCommand,
        playback: &PlaybackView,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            ControlCommand::Play => self.playback_cmds.push(PlaybackCmd::Resume),
            ControlCommand::Pause => self.playback_cmds.push(PlaybackCmd::Pause),
            ControlCommand::Toggle => self.playback_cmds.push(PlaybackCmd::Toggle),
            ControlCommand::Next => self.playback_cmds.push(PlaybackCmd::Next),
            ControlCommand::Prev => self.playback_cmds.push(PlaybackCmd::Previous),
            ControlCommand::Seek { position_ms } => {
                self.playback_cmds.push(PlaybackCmd::SeekTo(Duration::from_millis(position_ms)));
            }
            ControlCommand::SetVolume { volume } => {
                if volume.is_finite() {
                    self.playback_cmds.push(PlaybackCmd::Volume(volume.clamp(0.0, 1.0)));
                }
            }
            ControlCommand::SetMuted { muted } => {
                if muted != playback.muted {
                    self.playback_cmds.push(PlaybackCmd::ToggleMute);
                }
            }
            ControlCommand::ToggleShuffle => self.playback_cmds.push(PlaybackCmd::ToggleShuffle),
            ControlCommand::CycleRepeat => self.playback_cmds.push(PlaybackCmd::CycleRepeat),
            ControlCommand::PlayListAt { index } => self.playback_cmds.push(PlaybackCmd::PlayAt(index)),
            ControlCommand::Transfer { tracks, index, position_ms, playing } => {
                if !tracks.is_empty() {
                    // Receiving a transfer also releases any outgoing remote target we were controlling.
                    if self.view.target.is_some() {
                        self.clear_target();
                        effects.push(Effect::Connect(ConnectOp::Disconnect));
                    }
                    self.playback_cmds.push(PlaybackCmd::TransferIn {
                        tracks,
                        index,
                        position: Duration::from_millis(position_ms),
                        playing,
                    });
                    self.raise(ConnectEvent::ReceivedTransfer);
                }
            }
            ControlCommand::PullTransfer => {
                let tracks: Vec<Track> =
                    playback.queue.entries().take(MAX_TRANSFER_QUEUE).map(|(_, t)| t.clone()).collect();
                let index = playback.queue.position().unwrap_or(0).min(tracks.len().saturating_sub(1));
                let position_ms = u64::try_from(playback.clock.at(now).as_millis()).unwrap_or(0);
                let playing = playback.is_playing() || !tracks.is_empty();
                effects.push(Effect::Connect(ConnectOp::SendHandoff {
                    client_id,
                    tracks,
                    index,
                    position_ms,
                    playing,
                }));
                self.playback_cmds.push(PlaybackCmd::Pause);
            }
        }
    }

    fn clear_target(&mut self) {
        self.awaiting_handoff = false;
        let view = Arc::make_mut(&mut self.view);
        view.target = None;
        view.connecting_to = None;
        self.rebuild_devices();
    }

    fn rebuild_devices(&mut self) {
        let local_fp = self.account.as_ref().map(|a| a.fingerprint.as_str());
        let active_id = self.view.target.as_ref().map(|t| t.id);
        let mut list: Vec<ConnectDevice> = self
            .peers
            .values()
            .map(|peer| ConnectDevice {
                id: peer.id,
                name: peer.name.clone(),
                kind: peer.kind,
                addr: peer.addr,
                same_account: local_fp.is_some_and(|fp| peer.account_fp.as_deref() == Some(fp)),
                requires_pin: peer.requires_pin,
                connected: active_id == Some(peer.id),
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        let arc: Arc<[ConnectDevice]> = Arc::from(list);
        if self.view.devices != arc {
            Arc::make_mut(&mut self.view).devices = arc;
        }
    }

    fn refresh_controlled_by(&mut self) {
        let next = self.controllers.values().min().cloned();
        if self.view.controlled_by != next {
            Arc::make_mut(&mut self.view).controlled_by = next;
        }
    }

    fn raise(&mut self, event: ConnectEvent) {
        self.event_seq += 1;
        let seq = self.event_seq;
        let events = Arc::make_mut(&mut Arc::make_mut(&mut self.view).events);
        events.push_back(ConnectRaised { seq, event });
        while events.len() > EVENTS {
            events.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::{AlbumRef, ArtistRef, Licence};

    fn track(n: u128) -> Track {
        Track {
            id: Uuid::from_u128(n),
            title: format!("Track {n}"),
            track_no: Some(1),
            duration_ms: 180_000,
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

    fn peer(id: Uuid, name: &str, fp: Option<&str>, requires_pin: bool) -> DiscoveredPeer {
        DiscoveredPeer {
            id,
            fullname: format!("psytify-{id}._psytify._tcp.local."),
            name: name.into(),
            kind: DeviceKind::Mobile,
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)), 40000),
            account_fp: fp.map(str::to_owned),
            requires_pin,
        }
    }

    #[test]
    fn discovery_state_machine_adds_updates_and_removes_peers() {
        let mut connect = Connect::new(false);
        let now = Instant::now();
        let pb = PlaybackView::default();
        let mut effects = Vec::new();
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);

        connect.event(Event::PeerUp(peer(p2, "Phone B", None, true)), &pb, now, &mut effects);
        connect.event(Event::PeerUp(peer(p1, "Desktop A", None, true)), &pb, now, &mut effects);
        assert_eq!(connect.view.devices.len(), 2);
        assert_eq!(connect.view.devices[0].name, "Desktop A");
        assert_eq!(connect.view.devices[1].name, "Phone B");

        connect.event(Event::PeerDown(p1), &pb, now, &mut effects);
        assert_eq!(connect.view.devices.len(), 1);
        assert_eq!(connect.view.devices[0].id, p2);
    }

    #[test]
    fn selecting_signed_out_peer_prompts_pin_until_submitted() {
        let mut connect = Connect::new(false);
        let now = Instant::now();
        let pb = PlaybackView::default();
        let mut effects = Vec::new();
        let p1 = Uuid::from_u128(10);

        connect.event(Event::PeerUp(peer(p1, "Phone", None, true)), &pb, now, &mut effects);
        connect.apply(ConnectCmd::SelectDevice { id: p1, pin: None }, &pb, &mut effects);
        assert!(effects.is_empty(), "must prompt PIN instead of connecting unauthenticated");
        assert_eq!(connect.view.pin_prompt.as_ref().map(|p| p.device_id), Some(p1));

        connect.apply(ConnectCmd::SubmitPin { id: p1, pin: "12".into() }, &pb, &mut effects);
        assert!(connect.view.pin_prompt.as_ref().and_then(|p| p.error.as_ref()).is_some());
        assert!(effects.is_empty());

        connect.apply(ConnectCmd::SubmitPin { id: p1, pin: "654321".into() }, &pb, &mut effects);
        assert_eq!(effects.len(), 1);
        assert!(matches!(effects[0], Effect::Connect(ConnectOp::Connect { peer_id, .. }) if peer_id == p1));
    }

    #[test]
    fn transfer_semantics_hand_off_queue_and_pause_source() {
        let mut source = Connect::new(false);
        let now = Instant::now();
        let mut pb = PlaybackView::default();
        Arc::make_mut(&mut pb.queue).replace(vec![track(1), track(2)], 1, 7);
        pb.state = PlaybackState::Playing;
        pb.clock = Clock::running(Duration::from_secs(42), now);

        let p1 = Uuid::from_u128(99);
        let mut effects = Vec::new();
        source.apply(
            ConnectCmd::ConnectDirect {
                id: p1,
                name: "Speaker PC".into(),
                kind: DeviceKind::Desktop,
                addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 50000),
                pin: Some("123456".into()),
                transfer: true,
            },
            &pb,
            &mut effects,
        );
        effects.clear();

        source.event(
            Event::Connected {
                peer_id: p1,
                device_name: "Speaker PC".into(),
                device_kind: DeviceKind::Desktop,
            },
            &pb,
            now,
            &mut effects,
        );
        // Source pauses locally and sends Transfer at exact index 1 & 42s.
        assert!(matches!(source.take_playback().as_slice(), [PlaybackCmd::Pause]));
        assert!(source.view.is_controlling_remote());
        assert!(effects.iter().any(|e| matches!(
            e,
            Effect::Connect(ConnectOp::SendCommand(ControlCommand::Transfer { tracks, index: 1, position_ms: 42_000, playing: true }))
            if tracks.len() == 2
        )));

        // Subsequent playback commands route to remote target.
        effects.clear();
        assert!(source.route_playback(&PlaybackCmd::Next, now, &mut effects));
        assert!(matches!(
            effects.as_slice(),
            [Effect::Connect(ConnectOp::SendCommand(ControlCommand::Next))]
        ));
    }
}
