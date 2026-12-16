//! Async LAN Connect server, client, and mDNS coordinator running on a dedicated thread
//! (mirroring `crate::jam::Link`), keeping the core reducer purely synchronous.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use mdns_sd::ServiceEvent;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use tokio_tungstenite::{accept_async, connect_async, tungstenite::Message};
use uuid::Uuid;

use crate::api::Track;
use crate::connect::auth::{
    HelloAuth, MAX_PIN_ATTEMPTS, compute_hello_hmac, derive_pin_key, derive_session_key, generate_pin,
    now_unix_ms, open, random_nonce, seal, verify_hello_hmac,
};
use crate::connect::discovery::{DiscoveredPeer, MdnsHandle, peer_from_resolved};
use crate::connect::protocol::{
    ControlCommand, DeviceKind, MAX_FRAME_BYTES, PROTOCOL_VERSION, RemoteState, ServerPayload, WireFrame,
    decode_frame, encode_frame,
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);

/// Shared account secret derived from the signed-in user ID (redacted in `Debug`).
#[derive(Clone, PartialEq, Eq)]
pub struct AccountSecret {
    pub fingerprint: String,
    pub key: [u8; 32],
}

impl std::fmt::Debug for AccountSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountSecret").field("fingerprint", &self.fingerprint).finish_non_exhaustive()
    }
}

/// Operations requested by the Connect reducer (`Effect::Connect`).
#[derive(Debug, Clone)]
pub enum ConnectOp {
    Start {
        device_id: Uuid,
        device_name: String,
        device_kind: DeviceKind,
        bind_addr: SocketAddr,
        mdns: bool,
        account: Option<AccountSecret>,
        pin: String,
    },
    SetIdentity {
        device_name: String,
        account: Option<AccountSecret>,
        pin: String,
    },
    PublishState(Box<RemoteState>),
    SendHandoff {
        client_id: Uuid,
        tracks: Vec<Track>,
        index: usize,
        position_ms: u64,
        playing: bool,
    },
    Connect {
        peer_id: Uuid,
        addr: SocketAddr,
        device_name: String,
        device_kind: DeviceKind,
        pin: Option<String>,
    },
    SendCommand(ControlCommand),
    Disconnect,
    RefreshDiscovery,
    Stop,
}

/// Events emitted by the Connect link back to the core reducer (`Input::Connect`).
#[derive(Debug, Clone)]
pub enum Event {
    Listening { port: u16 },
    ListenFailed(String),
    PeerUp(DiscoveredPeer),
    PeerDown(Uuid),
    PinRotated(String),
    ControllerAttached { client_id: Uuid, client_name: String },
    ControllerDetached { client_id: Uuid },
    IncomingCommand { client_id: Uuid, command: ControlCommand },
    Connected { peer_id: Uuid, device_name: String, device_kind: DeviceKind },
    PinRequired { peer_id: Uuid, device_name: String, reason: Option<String>, locked: bool },
    ConnectionFailed { peer_id: Uuid, reason: String },
    RemoteState(Box<RemoteState>),
    TransferHandoff { tracks: Vec<Track>, index: usize, position_ms: u64, playing: bool },
    Disconnected { peer_id: Uuid, reason: Option<String> },
}

/// Handle held by the core host for driving the LAN Connect background thread.
pub struct Link {
    ops: mpsc::UnboundedSender<ConnectOp>,
    pub events: mpsc::UnboundedReceiver<Event>,
}

impl Link {
    pub fn start() -> Self {
        let (ops, op_rx) = mpsc::unbounded_channel();
        let (event_tx, events) = mpsc::unbounded_channel();
        let _ = thread::Builder::new().name("psytify-connect".into()).spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
                let _ = event_tx.send(Event::ListenFailed("Impossibile avviare Connect".into()));
                return;
            };
            runtime.block_on(actor(op_rx, event_tx));
        });
        Self { ops, events }
    }

    pub fn send(&self, op: ConnectOp) {
        let _ = self.ops.send(op);
    }
}

struct ServerAuth {
    device_id: Uuid,
    device_name: String,
    device_kind: DeviceKind,
    account: Option<AccountSecret>,
    pin: String,
    failed_pin_attempts: u32,
    auth_generation: u64,
}

#[derive(Clone)]
struct ServerShared {
    auth: Arc<Mutex<ServerAuth>>,
    auth_notify: watch::Sender<u64>,
    state_tx: watch::Sender<Option<RemoteState>>,
    clients: Arc<Mutex<HashMap<Uuid, mpsc::UnboundedSender<ServerPayload>>>>,
    events: mpsc::UnboundedSender<Event>,
    client_seq: Arc<AtomicU64>,
}

struct ClientTask {
    peer_id: Uuid,
    commands: mpsc::UnboundedSender<ControlCommand>,
    abort: tokio::sync::oneshot::Sender<()>,
}

async fn actor(mut ops: mpsc::UnboundedReceiver<ConnectOp>, events: mpsc::UnboundedSender<Event>) {
    let mut server_shared: Option<ServerShared> = None;
    let mut accept_abort: Option<tokio::sync::oneshot::Sender<()>> = None;
    let mut mdns: Option<MdnsHandle> = None;
    let mut mdns_rx: Option<mdns_sd::Receiver<ServiceEvent>> = None;
    let mut mdns_peers: HashMap<String, Uuid> = HashMap::new();
    let mut self_id: Option<Uuid> = None;
    let mut listen_port: u16 = 0;
    let mut client: Option<ClientTask> = None;

    loop {
        tokio::select! {
            op = ops.recv() => {
                let Some(op) = op else { break };
                match op {
                    ConnectOp::Start { device_id, device_name, device_kind, bind_addr, mdns: enable_mdns, account, pin } => {
                        if let Some(tx) = accept_abort.take() {
                            let _ = tx.send(());
                        }
                        if let Some(handle) = mdns.take() {
                            handle.shutdown();
                        }
                        mdns_rx = None;
                        mdns_peers.clear();
                        self_id = Some(device_id);
                        listen_port = 0;

                        let (auth_notify, _) = watch::channel(0u64);
                        let (state_tx, _) = watch::channel(None);
                        let shared = ServerShared {
                            auth: Arc::new(Mutex::new(ServerAuth {
                                device_id,
                                device_name: device_name.clone(),
                                device_kind,
                                account: account.clone(),
                                pin,
                                failed_pin_attempts: 0,
                                auth_generation: 0,
                            })),
                            auth_notify,
                            state_tx,
                            clients: Arc::new(Mutex::new(HashMap::new())),
                            events: events.clone(),
                            client_seq: Arc::new(AtomicU64::new(1)),
                        };

                        match TcpListener::bind(bind_addr).await {
                            Ok(listener) => {
                                let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
                                listen_port = port;
                                let _ = events.send(Event::Listening { port });

                                let (abort_tx, mut abort_rx) = tokio::sync::oneshot::channel();
                                accept_abort = Some(abort_tx);
                                let shared_clone = shared.clone();
                                tokio::spawn(async move {
                                    loop {
                                        tokio::select! {
                                            accepted = listener.accept() => {
                                                let Ok((stream, _)) = accepted else { break };
                                                let peer_shared = shared_clone.clone();
                                                tokio::spawn(handle_incoming(stream, peer_shared));
                                            }
                                            _ = &mut abort_rx => break,
                                        }
                                    }
                                });

                                if enable_mdns && port != 0 {
                                    match MdnsHandle::start(device_id) {
                                        Ok((mut handle, rx)) => {
                                            let fp = account.as_ref().map(|a| a.fingerprint.as_str());
                                            let _ = handle.advertise(&device_name, device_kind, port, fp);
                                            mdns = Some(handle);
                                            mdns_rx = Some(rx);
                                        }
                                        Err(err) => {
                                            let _ = events.send(Event::ListenFailed(format!("mDNS non disponibile: {err}")));
                                        }
                                    }
                                }
                                server_shared = Some(shared);
                            }
                            Err(err) => {
                                let _ = events.send(Event::ListenFailed(format!("Porta Connect non disponibile: {err}")));
                            }
                        }
                    }
                    ConnectOp::SetIdentity { device_name, account, pin } => {
                        if let Some(shared) = &server_shared {
                            let (kind, port, next_gen) = {
                                let mut auth = shared.auth.lock().unwrap_or_else(PoisonError::into_inner);
                                let changed_account = auth.account != account;
                                auth.device_name = device_name.clone();
                                auth.account = account.clone();
                                auth.pin = pin;
                                auth.failed_pin_attempts = 0;
                                if changed_account {
                                    auth.auth_generation += 1;
                                }
                                (auth.device_kind, listen_port, auth.auth_generation)
                            };
                            let _ = shared.auth_notify.send(next_gen);
                            if let Some(handle) = &mut mdns {
                                let fp = account.as_ref().map(|a| a.fingerprint.as_str());
                                let _ = handle.advertise(&device_name, kind, port, fp);
                            }
                        }
                    }
                    ConnectOp::PublishState(state) => {
                        if let Some(shared) = &server_shared {
                            let _ = shared.state_tx.send(Some(*state));
                        }
                    }
                    ConnectOp::SendHandoff { client_id, tracks, index, position_ms, playing } => {
                        if let Some(shared) = &server_shared {
                            let tx = shared.clients.lock().unwrap_or_else(PoisonError::into_inner).get(&client_id).cloned();
                            if let Some(tx) = tx {
                                let _ = tx.send(ServerPayload::TransferHandoff { tracks, index, position_ms, playing });
                            }
                        }
                    }
                    ConnectOp::Connect { peer_id, addr, device_name, device_kind: _, pin } => {
                        if let Some(old) = client.take() {
                            let _ = old.abort.send(());
                        }
                        let (local_id, local_name, account) = match &server_shared {
                            Some(shared) => {
                                let auth = shared.auth.lock().unwrap_or_else(PoisonError::into_inner);
                                (auth.device_id, auth.device_name.clone(), auth.account.clone())
                            }
                            None => (Uuid::new_v4(), "Psytify".to_owned(), None),
                        };
                        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
                        let (abort_tx, abort_rx) = tokio::sync::oneshot::channel();
                        let events_clone = events.clone();
                        tokio::spawn(run_client(
                            ClientConfig {
                                peer_id,
                                addr,
                                fallback_name: device_name,
                                local_id,
                                local_name,
                                account,
                                pin,
                            },
                            cmd_rx,
                            abort_rx,
                            events_clone,
                        ));
                        client = Some(ClientTask { peer_id, commands: cmd_tx, abort: abort_tx });
                    }
                    ConnectOp::SendCommand(command) => {
                        if let Some(active) = &client {
                            let _ = active.commands.send(command);
                        }
                    }
                    ConnectOp::Disconnect => {
                        if let Some(old) = client.take() {
                            let _ = old.abort.send(());
                            let _ = events.send(Event::Disconnected { peer_id: old.peer_id, reason: None });
                        }
                    }
                    ConnectOp::RefreshDiscovery => {
                        if let Some(handle) = &mdns
                            && let Ok(rx) = handle.rebrowse()
                        {
                            mdns_peers.clear();
                            mdns_rx = Some(rx);
                        }
                    }
                    ConnectOp::Stop => break,
                }
            }
            mdns_event = async {
                match &mdns_rx {
                    Some(rx) => rx.recv_async().await.ok(),
                    None => std::future::pending().await,
                }
            } => {
                match mdns_event {
                    Some(ServiceEvent::ServiceResolved(resolved)) => {
                        if let Some(id) = self_id
                            && let Some(peer) = peer_from_resolved(&resolved, id)
                        {
                            mdns_peers.insert(peer.fullname.clone(), peer.id);
                            let _ = events.send(Event::PeerUp(peer));
                        }
                    }
                    Some(ServiceEvent::ServiceRemoved(_, fullname)) => {
                        if let Some(id) = mdns_peers.remove(&fullname) {
                            let _ = events.send(Event::PeerDown(id));
                        }
                    }
                    Some(_) => {}
                    None => {
                        mdns_rx = None;
                    }
                }
            }
        }
    }

    if let Some(old) = client.take() {
        let _ = old.abort.send(());
    }
    if let Some(tx) = accept_abort.take() {
        let _ = tx.send(());
    }
    if let Some(handle) = mdns.take() {
        handle.shutdown();
    }
}

enum PinFailure {
    Unavailable,
    Wrong { locked: bool, rotated: Option<String> },
}

async fn handle_incoming(stream: TcpStream, shared: ServerShared) {
    let Ok(mut ws) = accept_async(stream).await else { return };
    let Some(server_nonce) = random_nonce() else { return };
    let (device_id, device_name, device_kind, requires_pin, auth_gen) = {
        let auth = shared.auth.lock().unwrap_or_else(PoisonError::into_inner);
        (
            auth.device_id,
            auth.device_name.clone(),
            auth.device_kind,
            auth.account.is_none(),
            auth.auth_generation,
        )
    };
    let hello = WireFrame::ServerHello {
        version: PROTOCOL_VERSION,
        device_id,
        device_name: device_name.clone(),
        device_kind,
        requires_pin,
        server_nonce: server_nonce.clone(),
    };
    let Ok(hello_text) = encode_frame(&hello) else { return };
    if ws.send(Message::Text(hello_text.into())).await.is_err() {
        return;
    }

    // Must authenticate before receiving state or sending any control command.
    let auth_frame = match timeout(HANDSHAKE_TIMEOUT, ws.next()).await {
        Ok(Some(Ok(Message::Text(text)))) if text.len() <= MAX_FRAME_BYTES => match decode_frame(&text) {
            Ok(frame) => frame,
            Err(_) => return,
        },
        _ => return,
    };

    let (client_id, client_name, session_key, used_account) = match auth_frame {
        WireFrame::AuthAccount { client_id, client_name, client_nonce, timestamp_ms, hmac } => {
            let account = shared.auth.lock().unwrap_or_else(PoisonError::into_inner).account.clone();
            let Some(account) = account else {
                let _ = send_auth_failed(
                    &mut ws,
                    "Autenticazione account disattivata su questo dispositivo",
                    false,
                )
                .await;
                return;
            };
            let now_ms = now_unix_ms();
            let auth_check = HelloAuth {
                shared_key: &account.key,
                domain: "auth",
                server_nonce: &server_nonce,
                client_nonce: &client_nonce,
                client_id,
                timestamp_ms,
            };
            if !verify_hello_hmac(&auth_check, now_ms, &hmac) {
                let _ = send_auth_failed(&mut ws, "Credenziali account non corrispondenti", false).await;
                return;
            }
            let session_key = derive_session_key(&account.key, &server_nonce, &client_nonce);
            (client_id, client_name, session_key, true)
        }
        WireFrame::AuthPin { client_id, client_name, client_nonce, timestamp_ms, hmac } => {
            let now_ms = now_unix_ms();
            let outcome = {
                let mut auth = shared.auth.lock().unwrap_or_else(PoisonError::into_inner);
                if auth.account.is_some() || auth.pin.trim().is_empty() {
                    // PIN pairing exists only for signed-out devices. A signed-in server keeps a hidden
                    // PIN internally, which must never be a way in; an empty PIN is a key anyone can derive.
                    Err(PinFailure::Unavailable)
                } else {
                    let pin_key = derive_pin_key(auth.device_id, &auth.pin);
                    let pin_check = HelloAuth {
                        shared_key: &pin_key,
                        domain: "pair",
                        server_nonce: &server_nonce,
                        client_nonce: &client_nonce,
                        client_id,
                        timestamp_ms,
                    };
                    if verify_hello_hmac(&pin_check, now_ms, &hmac) {
                        auth.failed_pin_attempts = 0;
                        Ok(derive_session_key(&pin_key, &server_nonce, &client_nonce))
                    } else {
                        auth.failed_pin_attempts += 1;
                        if auth.failed_pin_attempts >= MAX_PIN_ATTEMPTS {
                            auth.failed_pin_attempts = 0;
                            let next_pin = generate_pin().unwrap_or_default();
                            auth.pin = next_pin.clone();
                            Err(PinFailure::Wrong { locked: true, rotated: Some(next_pin) })
                        } else {
                            Err(PinFailure::Wrong { locked: false, rotated: None })
                        }
                    }
                }
            };
            match outcome {
                Ok(session_key) => (client_id, client_name, session_key, false),
                Err(PinFailure::Unavailable) => {
                    let _ = send_auth_failed(
                        &mut ws,
                        "Accesso con PIN non disponibile su questo dispositivo",
                        false,
                    )
                    .await;
                    return;
                }
                Err(PinFailure::Wrong { locked, rotated }) => {
                    if let Some(pin) = rotated {
                        let _ = shared.events.send(Event::PinRotated(pin));
                    }
                    let msg = if locked {
                        "Troppi tentativi PIN errati. Codice rigenerato."
                    } else {
                        "Codice PIN non corretto"
                    };
                    let _ = send_auth_failed(&mut ws, msg, locked).await;
                    return;
                }
            }
        }
        _ => {
            let _ = send_auth_failed(&mut ws, "Autenticazione richiesta", false).await;
            return;
        }
    };

    let Ok(ok_text) = encode_frame(&WireFrame::AuthOk { device_id, device_name }) else { return };
    if ws.send(Message::Text(ok_text.into())).await.is_err() {
        return;
    }

    let unique_client_id = if client_id == Uuid::nil() { Uuid::new_v4() } else { client_id };
    let _ = shared
        .events
        .send(Event::ControllerAttached { client_id: unique_client_id, client_name: client_name.clone() });

    let (direct_tx, mut direct_rx) = mpsc::unbounded_channel();
    shared.clients.lock().unwrap_or_else(PoisonError::into_inner).insert(unique_client_id, direct_tx);

    let mut state_rx = shared.state_tx.subscribe();
    let mut auth_rx = shared.auth_notify.subscribe();
    let mut out_seq: u64 = 1;
    let mut expected_in_seq: u64 = 1;
    let mut seen_nonces = HashSet::new();

    let initial = state_rx.borrow_and_update().clone();
    if let Some(initial) = initial
        && send_server_payload(&mut ws, &session_key, &mut out_seq, &ServerPayload::State(Box::new(initial)))
            .await
            .is_err()
    {
        cleanup_client(&shared, unique_client_id);
        return;
    }

    loop {
        tokio::select! {
            changed = state_rx.changed() => {
                if changed.is_err() { break; }
                let maybe_state = state_rx.borrow_and_update().clone();
                if let Some(state) = maybe_state
                    && send_server_payload(&mut ws, &session_key, &mut out_seq, &ServerPayload::State(Box::new(state)))
                        .await
                        .is_err()
                {
                    break;
                }
            }
            direct = direct_rx.recv() => {
                let Some(payload) = direct else { break };
                if send_server_payload(&mut ws, &session_key, &mut out_seq, &payload).await.is_err() {
                    break;
                }
            }
            changed = auth_rx.changed(), if used_account => {
                if changed.is_err() || *auth_rx.borrow_and_update() != auth_gen {
                    // User signed out or switched account: immediately terminate account-authenticated sessions.
                    break;
                }
            }
            incoming = ws.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if text.len() > MAX_FRAME_BYTES {
                            break;
                        }
                        let Ok(WireFrame::Envelope(env)) = decode_frame(&text) else {
                            break;
                        };
                        let now_ms = now_unix_ms();
                        let Ok(cmd) = open::<ControlCommand>(&session_key, &env, expected_in_seq, now_ms, &mut seen_nonces) else {
                            let _ = send_server_payload(
                                &mut ws,
                                &session_key,
                                &mut out_seq,
                                &ServerPayload::Error { message: "Comando rifiutato: autenticazione non valida".into() },
                            ).await;
                            break;
                        };
                        expected_in_seq = env.seq.saturating_add(1);
                        let _ = shared.events.send(Event::IncomingCommand {
                            client_id: unique_client_id,
                            command: cmd,
                        });
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if ws.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }

    let _ = shared.client_seq.fetch_add(1, Ordering::Relaxed);
    cleanup_client(&shared, unique_client_id);
}

fn cleanup_client(shared: &ServerShared, client_id: Uuid) {
    shared.clients.lock().unwrap_or_else(PoisonError::into_inner).remove(&client_id);
    let _ = shared.events.send(Event::ControllerDetached { client_id });
}

async fn send_auth_failed<S>(ws: &mut S, reason: &str, locked: bool) -> Result<(), ()>
where
    S: futures_util::Sink<Message> + Unpin,
{
    let text = encode_frame(&WireFrame::AuthFailed { reason: reason.to_owned(), locked }).map_err(|_| ())?;
    ws.send(Message::Text(text.into())).await.map_err(|_| ())
}

async fn send_server_payload<S>(
    ws: &mut S,
    session_key: &[u8; 32],
    out_seq: &mut u64,
    payload: &ServerPayload,
) -> Result<(), ()>
where
    S: futures_util::Sink<Message> + Unpin,
{
    let seq = *out_seq;
    *out_seq = seq.saturating_add(1);
    let nonce = random_nonce().ok_or(())?;
    let env = seal(session_key, seq, payload, now_unix_ms(), nonce).map_err(|_| ())?;
    let text = encode_frame(&WireFrame::Envelope(env)).map_err(|_| ())?;
    ws.send(Message::Text(text.into())).await.map_err(|_| ())
}

struct ClientConfig {
    peer_id: Uuid,
    addr: SocketAddr,
    fallback_name: String,
    local_id: Uuid,
    local_name: String,
    account: Option<AccountSecret>,
    pin: Option<String>,
}

async fn run_client(
    cfg: ClientConfig,
    mut commands: mpsc::UnboundedReceiver<ControlCommand>,
    mut abort: tokio::sync::oneshot::Receiver<()>,
    events: mpsc::UnboundedSender<Event>,
) {
    let ClientConfig { peer_id, addr, fallback_name, local_id, local_name, account, pin } = cfg;
    let url = format!("ws://{addr}");
    let mut ws = match timeout(CONNECT_TIMEOUT, connect_async(&url)).await {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(err)) => {
            let _ = events
                .send(Event::ConnectionFailed { peer_id, reason: format!("Connessione fallita: {err}") });
            return;
        }
        Err(_) => {
            let _ = events
                .send(Event::ConnectionFailed { peer_id, reason: "Dispositivo non raggiungibile".into() });
            return;
        }
    };

    let hello = match timeout(HANDSHAKE_TIMEOUT, ws.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => match decode_frame(&text) {
            Ok(WireFrame::ServerHello {
                version,
                device_id,
                device_name,
                device_kind,
                requires_pin,
                server_nonce,
            }) if version == PROTOCOL_VERSION => {
                (device_id, device_name, device_kind, requires_pin, server_nonce)
            }
            _ => {
                let _ = events.send(Event::ConnectionFailed {
                    peer_id,
                    reason: "Protocollo dispositivo non compatibile".into(),
                });
                return;
            }
        },
        _ => {
            let _ = events
                .send(Event::ConnectionFailed { peer_id, reason: "Il dispositivo non ha risposto".into() });
            return;
        }
    };

    let (target_id, target_name, target_kind, requires_pin, server_nonce) = hello;
    let display_name = if target_name.is_empty() { fallback_name } else { target_name };
    let Some(client_nonce) = random_nonce() else {
        let _ = events
            .send(Event::ConnectionFailed { peer_id, reason: "Connessione sicura non disponibile".into() });
        return;
    };
    let now_ms = now_unix_ms();

    let (auth_frame, session_key) = if !requires_pin && let Some(account) = &account {
        let hmac = compute_hello_hmac(&HelloAuth {
            shared_key: &account.key,
            domain: "auth",
            server_nonce: &server_nonce,
            client_nonce: &client_nonce,
            client_id: local_id,
            timestamp_ms: now_ms,
        });
        let frame = WireFrame::AuthAccount {
            client_id: local_id,
            client_name: local_name,
            client_nonce: client_nonce.clone(),
            timestamp_ms: now_ms,
            hmac,
        };
        let key = derive_session_key(&account.key, &server_nonce, &client_nonce);
        (frame, key)
    } else if !requires_pin {
        // The target is signed in and only accepts the same account; it has no PIN to type.
        let _ = events.send(Event::ConnectionFailed {
            peer_id,
            reason: "Dispositivo collegato a un account: accedi con lo stesso account".into(),
        });
        return;
    } else if let Some(pin) = pin {
        let pin_key = derive_pin_key(target_id, &pin);
        let hmac = compute_hello_hmac(&HelloAuth {
            shared_key: &pin_key,
            domain: "pair",
            server_nonce: &server_nonce,
            client_nonce: &client_nonce,
            client_id: local_id,
            timestamp_ms: now_ms,
        });
        let frame = WireFrame::AuthPin {
            client_id: local_id,
            client_name: local_name,
            client_nonce: client_nonce.clone(),
            timestamp_ms: now_ms,
            hmac,
        };
        let key = derive_session_key(&pin_key, &server_nonce, &client_nonce);
        (frame, key)
    } else {
        let _ = events.send(Event::PinRequired {
            peer_id,
            device_name: display_name,
            reason: None,
            locked: false,
        });
        return;
    };

    let Ok(auth_text) = encode_frame(&auth_frame) else { return };
    if ws.send(Message::Text(auth_text.into())).await.is_err() {
        let _ =
            events.send(Event::ConnectionFailed { peer_id, reason: "Invio autenticazione fallito".into() });
        return;
    }

    match timeout(HANDSHAKE_TIMEOUT, ws.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => match decode_frame(&text) {
            Ok(WireFrame::AuthOk { .. }) => {}
            Ok(WireFrame::AuthFailed { reason, locked }) => {
                if requires_pin || account.is_none() {
                    let _ = events.send(Event::PinRequired {
                        peer_id,
                        device_name: display_name,
                        reason: Some(reason),
                        locked,
                    });
                } else {
                    let _ = events.send(Event::ConnectionFailed { peer_id, reason });
                }
                return;
            }
            _ => {
                let _ =
                    events.send(Event::ConnectionFailed { peer_id, reason: "Risposta non valida".into() });
                return;
            }
        },
        _ => {
            let _ = events.send(Event::ConnectionFailed { peer_id, reason: "Timeout autenticazione".into() });
            return;
        }
    }

    let _ = events.send(Event::Connected { peer_id, device_name: display_name, device_kind: target_kind });

    let mut out_seq: u64 = 1;
    let mut expected_in_seq: u64 = 1;
    let mut seen_nonces = HashSet::new();

    loop {
        tokio::select! {
            _ = &mut abort => break,
            cmd = commands.recv() => {
                let Some(cmd) = cmd else { break };
                let seq = out_seq;
                out_seq = seq.saturating_add(1);
                let Some(nonce) = random_nonce() else { continue };
                let Ok(env) = seal(&session_key, seq, &cmd, now_unix_ms(), nonce) else { continue };
                let Ok(text) = encode_frame(&WireFrame::Envelope(env)) else { continue };
                if ws.send(Message::Text(text.into())).await.is_err() {
                    let _ = events.send(Event::Disconnected { peer_id, reason: Some("Connessione persa".into()) });
                    return;
                }
            }
            incoming = ws.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if text.len() > MAX_FRAME_BYTES {
                            break;
                        }
                        let Ok(WireFrame::Envelope(env)) = decode_frame(&text) else {
                            break;
                        };
                        let Ok(payload) = open::<ServerPayload>(&session_key, &env, expected_in_seq, now_unix_ms(), &mut seen_nonces) else {
                            let _ = events.send(Event::Disconnected {
                                peer_id,
                                reason: Some("Messaggio remoto non autenticato".into()),
                            });
                            return;
                        };
                        expected_in_seq = env.seq.saturating_add(1);
                        match payload {
                            ServerPayload::State(state) => {
                                let _ = events.send(Event::RemoteState(state));
                            }
                            ServerPayload::TransferHandoff { tracks, index, position_ms, playing } => {
                                let _ = events.send(Event::TransferHandoff { tracks, index, position_ms, playing });
                            }
                            ServerPayload::Error { message } => {
                                let _ = events.send(Event::ConnectionFailed { peer_id, reason: message });
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if ws.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                        let _ = events.send(Event::Disconnected { peer_id, reason: Some("Dispositivo disconnesso".into()) });
                        return;
                    }
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use tokio::net::TcpStream;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

    use super::*;
    use crate::connect::auth::derive_account_key;

    type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

    const WAIT: Duration = Duration::from_secs(5);
    const PIN: &str = "123456";

    fn account(user: &str) -> AccountSecret {
        AccountSecret { fingerprint: format!("fp-{user}"), key: derive_account_key(user) }
    }

    async fn next_event(link: &mut Link) -> Event {
        timeout(WAIT, link.events.recv()).await.expect("timed out waiting for a Connect event").unwrap()
    }

    /// Starts a loopback server and returns it with its device id and port.
    async fn start_server(kind: DeviceKind, account: Option<AccountSecret>, pin: &str) -> (Link, Uuid, u16) {
        let mut link = Link::start();
        let device_id = Uuid::new_v4();
        link.send(ConnectOp::Start {
            device_id,
            device_name: "Server".into(),
            device_kind: kind,
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            mdns: false,
            account,
            pin: pin.into(),
        });
        let Event::Listening { port } = next_event(&mut link).await else { panic!("server did not listen") };
        (link, device_id, port)
    }

    async fn read_frame(ws: &mut Ws) -> Option<WireFrame> {
        match timeout(WAIT, ws.next()).await.expect("timed out waiting for a frame") {
            Some(Ok(Message::Text(text))) => decode_frame(&text).ok(),
            _ => None,
        }
    }

    /// Opens a raw socket and reads the `ServerHello`: returns it with its `requires_pin` and nonce.
    async fn raw_client(port: u16) -> (Ws, bool, String) {
        let (mut ws, _) = connect_async(format!("ws://127.0.0.1:{port}")).await.unwrap();
        let Some(WireFrame::ServerHello { requires_pin, server_nonce, .. }) = read_frame(&mut ws).await
        else {
            panic!("expected ServerHello")
        };
        (ws, requires_pin, server_nonce)
    }

    async fn send_frame(ws: &mut Ws, frame: &WireFrame) {
        ws.send(Message::Text(encode_frame(frame).unwrap().into())).await.unwrap();
    }

    fn auth_pin_frame(server_id: Uuid, server_nonce: &str, pin: &str) -> WireFrame {
        let key = derive_pin_key(server_id, pin);
        let client_nonce = random_nonce().expect("os randomness");
        let client_id = Uuid::new_v4();
        let timestamp_ms = now_unix_ms();
        let hmac = compute_hello_hmac(&HelloAuth {
            shared_key: &key,
            domain: "pair",
            server_nonce,
            client_nonce: &client_nonce,
            client_id,
            timestamp_ms,
        });
        WireFrame::AuthPin { client_id, client_name: "Raw".into(), client_nonce, timestamp_ms, hmac }
    }

    fn auth_account_frame(secret: &AccountSecret, server_nonce: &str) -> WireFrame {
        let client_nonce = random_nonce().expect("os randomness");
        let client_id = Uuid::new_v4();
        let timestamp_ms = now_unix_ms();
        let hmac = compute_hello_hmac(&HelloAuth {
            shared_key: &secret.key,
            domain: "auth",
            server_nonce,
            client_nonce: &client_nonce,
            client_id,
            timestamp_ms,
        });
        WireFrame::AuthAccount { client_id, client_name: "Raw".into(), client_nonce, timestamp_ms, hmac }
    }

    async fn assert_auth_failed(ws: &mut Ws, expect_locked: bool) {
        match read_frame(ws).await {
            Some(WireFrame::AuthFailed { locked, .. }) => assert_eq!(locked, expect_locked),
            other => panic!("expected AuthFailed, got {other:?}"),
        }
    }

    /// Runs a real client link against `port` and returns its first terminal event.
    async fn dial(
        port: u16,
        fallback_kind: DeviceKind,
        account: Option<AccountSecret>,
        pin: Option<String>,
        server_id: Uuid,
    ) -> Event {
        let mut client = Link::start();
        if account.is_some() {
            client.send(ConnectOp::Start {
                device_id: Uuid::new_v4(),
                device_name: "Client".into(),
                device_kind: DeviceKind::Desktop,
                bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
                mdns: false,
                account,
                pin: String::new(),
            });
            assert!(matches!(next_event(&mut client).await, Event::Listening { .. }));
        }
        client.send(ConnectOp::Connect {
            peer_id: server_id,
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            device_name: "Fallback".into(),
            device_kind: fallback_kind,
            pin,
        });
        let event = next_event(&mut client).await;
        client.send(ConnectOp::Stop);
        event
    }

    #[tokio::test]
    async fn signed_in_server_rejects_pin_auth_even_with_its_hidden_pin() {
        let (mut server, id, port) = start_server(DeviceKind::Desktop, Some(account("alice")), PIN).await;
        let (mut ws, requires_pin, nonce) = raw_client(port).await;
        assert!(!requires_pin, "a signed-in server advertises no PIN");

        send_frame(&mut ws, &auth_pin_frame(id, &nonce, PIN)).await;
        assert_auth_failed(&mut ws, false).await;
        assert!(
            timeout(Duration::from_millis(200), server.events.recv()).await.is_err(),
            "a rejected PIN login must not attach a controller"
        );
    }

    #[tokio::test]
    async fn signed_in_server_still_accepts_account_auth() {
        let (mut server, _, port) = start_server(DeviceKind::Desktop, Some(account("alice")), PIN).await;
        let (mut ws, _, nonce) = raw_client(port).await;
        send_frame(&mut ws, &auth_account_frame(&account("alice"), &nonce)).await;
        assert!(matches!(read_frame(&mut ws).await, Some(WireFrame::AuthOk { .. })));
        assert!(matches!(next_event(&mut server).await, Event::ControllerAttached { .. }));
    }

    #[tokio::test]
    async fn signed_out_server_accepts_the_pin_and_rejects_account_auth() {
        let (_server, id, port) = start_server(DeviceKind::Desktop, None, PIN).await;

        let (mut ws, requires_pin, nonce) = raw_client(port).await;
        assert!(requires_pin);
        send_frame(&mut ws, &auth_account_frame(&account("alice"), &nonce)).await;
        assert_auth_failed(&mut ws, false).await;

        let (mut ws, _, nonce) = raw_client(port).await;
        send_frame(&mut ws, &auth_pin_frame(id, &nonce, "000000")).await;
        assert_auth_failed(&mut ws, false).await;

        let (mut ws, _, nonce) = raw_client(port).await;
        send_frame(&mut ws, &auth_pin_frame(id, &nonce, PIN)).await;
        assert!(matches!(read_frame(&mut ws).await, Some(WireFrame::AuthOk { .. })));
    }

    #[tokio::test]
    async fn signed_out_server_without_a_pin_rejects_the_empty_pin_key() {
        let (_server, id, port) = start_server(DeviceKind::Desktop, None, "").await;
        let (mut ws, _, nonce) = raw_client(port).await;
        send_frame(&mut ws, &auth_pin_frame(id, &nonce, "")).await;
        assert_auth_failed(&mut ws, false).await;
    }

    #[tokio::test]
    async fn wrong_pins_rotate_the_pin_after_the_attempt_limit() {
        let (mut server, id, port) = start_server(DeviceKind::Desktop, None, PIN).await;
        for attempt in 1..=MAX_PIN_ATTEMPTS {
            let (mut ws, _, nonce) = raw_client(port).await;
            send_frame(&mut ws, &auth_pin_frame(id, &nonce, "000000")).await;
            assert_auth_failed(&mut ws, attempt == MAX_PIN_ATTEMPTS).await;
        }
        let Event::PinRotated(next) = next_event(&mut server).await else { panic!("expected PinRotated") };
        assert_ne!(next, PIN);
        let (mut ws, _, nonce) = raw_client(port).await;
        send_frame(&mut ws, &auth_pin_frame(id, &nonce, PIN)).await;
        assert_auth_failed(&mut ws, false).await;
    }

    #[tokio::test]
    async fn connected_event_keeps_the_kind_the_server_advertised() {
        let (_mobile, mobile_id, mobile_port) = start_server(DeviceKind::Mobile, None, PIN).await;
        let event = dial(mobile_port, DeviceKind::Desktop, None, Some(PIN.into()), mobile_id).await;
        assert!(
            matches!(event, Event::Connected { device_kind: DeviceKind::Mobile, .. }),
            "a Mobile server must stay Mobile, got {event:?}"
        );

        let (_desktop, desktop_id, desktop_port) = start_server(DeviceKind::Desktop, None, PIN).await;
        let event = dial(desktop_port, DeviceKind::Mobile, None, Some(PIN.into()), desktop_id).await;
        assert!(
            matches!(event, Event::Connected { device_kind: DeviceKind::Desktop, .. }),
            "a Desktop server must stay Desktop, got {event:?}"
        );
    }

    #[tokio::test]
    async fn signed_out_client_gets_a_failure_not_a_pin_prompt_from_a_signed_in_server() {
        let (_server, id, port) = start_server(DeviceKind::Desktop, Some(account("alice")), PIN).await;
        let event = dial(port, DeviceKind::Desktop, None, Some(PIN.into()), id).await;
        assert!(matches!(event, Event::ConnectionFailed { .. }), "got {event:?}");
    }

    #[tokio::test]
    async fn signed_in_clients_connect_only_with_the_same_account() {
        let (_server, id, port) = start_server(DeviceKind::Desktop, Some(account("alice")), PIN).await;
        let wrong = dial(port, DeviceKind::Desktop, Some(account("bob")), None, id).await;
        assert!(matches!(wrong, Event::ConnectionFailed { .. }), "got {wrong:?}");
        let right = dial(port, DeviceKind::Desktop, Some(account("alice")), None, id).await;
        assert!(matches!(right, Event::Connected { .. }), "got {right:?}");
    }
}
