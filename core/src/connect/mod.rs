//! Spotify-style LAN Connect: mDNS/DNS-SD discovery, authenticated local WebSocket control,
//! and lossless playback transfer between Psytify devices on the same Wi-Fi.

pub mod auth;
pub mod discovery;
pub mod link;
pub mod protocol;

pub use auth::{account_fingerprint, derive_account_key, derive_pin_key, generate_pin};
pub use discovery::{DiscoveredPeer, SERVICE_TYPE, default_device_name};
pub use link::{AccountSecret, ConnectOp, Event, Link};
pub use protocol::{
    ControlCommand, DeviceKind, MAX_TRANSFER_QUEUE, PROTOCOL_VERSION, QUEUE_HEAD_LIMIT, RemoteState,
    ServerPayload,
};

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use sha2::{Digest, Sha256};
    use tokio::sync::watch;
    use uuid::Uuid;

    use crate::api::models::{AlbumRef, ArtistRef, Licence};
    use crate::api::{Me, Track};
    use crate::auth::{ClerkApp, Session};
    use crate::command::{Command, ConnectCmd, PlaybackCmd, SocialCmd};
    use crate::config::{self, CoreConfig};
    use crate::connect::DeviceKind;
    use crate::host::{AudioChoice, Core, CoreOptions, RuntimeChoice, SystemChoice};
    use crate::offline::SavedTrack;
    use crate::player::PlaybackState;
    use crate::snapshot::Snapshot;

    const TONE_FLAC: &[u8] = include_bytes!("../../tests/fixtures/tone-4s.flac");
    const WAIT: Duration = Duration::from_secs(10);

    fn sample_track(n: u128) -> Track {
        Track {
            id: Uuid::from_u128(0xC0DE_0000 + n),
            title: format!("Loopback Tone {n}"),
            track_no: Some(n as u32),
            duration_ms: 4_000,
            audio_format: "flac".into(),
            downloadable: true,
            has_video: false,
            video_ready: false,
            artist: ArtistRef::new(Uuid::from_u128(0xA171_0000 + n), "Test Artist"),
            album: Some(AlbumRef { id: Uuid::from_u128(0xA1B0_0000 + n), title: "Test Album".into() }),
            licence: Licence { kind: "cc0".into(), attribution: "Test".into() },
            cover_url: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            released_on: None,
            original_released_on: None,
            popularity: None,
        }
    }

    fn setup_core(name: &str, tracks: &[Track]) -> (Core, PathBuf) {
        let dir = std::env::temp_dir().join(format!("psytify-connect-test-{name}-{}", Uuid::new_v4()));
        let dl_dir = dir.join("Download");
        std::fs::create_dir_all(&dl_dir).unwrap();
        let flac_path = dl_dir.join("tone-4s.flac");
        std::fs::write(&flac_path, TONE_FLAC).unwrap();
        let sha256 = hex::encode(Sha256::digest(TONE_FLAC));
        let size = TONE_FLAC.len() as u64;
        let saved: Vec<SavedTrack> = tracks
            .iter()
            .map(|track| SavedTrack {
                track: track.clone(),
                path: flac_path.clone(),
                format: "flac".into(),
                quality: None,
                size,
                sha256: sha256.clone(),
            })
            .collect();
        let core_cfg = CoreConfig { downloaded: crate::shared::Shared::from(saved), ..CoreConfig::default() };
        std::fs::write(config::file_in(&dir), serde_json::to_string(&core_cfg).unwrap()).unwrap();

        let core = Core::start(CoreOptions {
            runtime: RuntimeChoice::Own { workers: 2 },
            audio: AudioChoice::Detached,
            system: SystemChoice::None,
            data_dir: Some(dir.clone()),
            downloads_dir: Some(dl_dir),
            covers_dir: None,
        })
        .unwrap();
        (core, dir)
    }

    async fn until(
        changes: &mut watch::Receiver<Arc<Snapshot>>,
        pred: impl Fn(&Snapshot) -> bool,
    ) -> Arc<Snapshot> {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let current = Arc::clone(&changes.borrow_and_update());
            if pred(&current) {
                return current;
            }
            tokio::time::timeout_at(deadline, changes.changed())
                .await
                .expect("timed out waiting for core snapshot condition")
                .unwrap();
        }
    }

    fn cleanup_dir(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn loopback_two_cores_pin_auth_control_and_transfer() {
        let t1 = sample_track(1);
        let t2 = sample_track(2);
        let tracks = vec![t1.clone(), t2.clone()];

        let (core_a, dir_a) = setup_core("a", &tracks);
        let (core_b, dir_b) = setup_core("b", &tracks);
        let mut ch_a = core_a.changes();
        let mut ch_b = core_b.changes();

        let lo = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        core_a.send(Command::Connect(ConnectCmd::Start {
            bind_addr: lo,
            mdns: false,
            device_name: Some("Core A".into()),
        }));
        core_b.send(Command::Connect(ConnectCmd::Start {
            bind_addr: lo,
            mdns: false,
            device_name: Some("Core B".into()),
        }));

        let snap_a = until(&mut ch_a, |s| s.connect.this_device.port.is_some()).await;
        let snap_b = until(&mut ch_b, |s| s.connect.this_device.port.is_some()).await;
        let b_id = snap_b.connect.this_device.id;
        let b_port = snap_b.connect.this_device.port.unwrap();
        let b_pin = snap_b.connect.this_device.pin.clone().unwrap();
        let b_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), b_port);
        assert!(snap_a.connect.this_device.port.is_some());

        // 1) Invalid PIN must be rejected and leave target untouched.
        core_a.send(Command::Connect(ConnectCmd::ConnectDirect {
            id: b_id,
            name: "Core B".into(),
            kind: DeviceKind::Desktop,
            addr: b_addr,
            pin: Some("000000".into()),
            transfer: false,
        }));
        let rejected =
            until(&mut ch_a, |s| s.connect.pin_prompt.as_ref().is_some_and(|p| p.error.is_some())).await;
        assert_eq!(rejected.connect.pin_prompt.as_ref().unwrap().device_id, b_id);
        assert!(!rejected.connect.is_controlling_remote());
        core_a.send(Command::Connect(ConnectCmd::CancelPin));

        // 2) Core A plays track index 1 and seeks to 1200 ms locally.
        core_a.send(Command::Playback(PlaybackCmd::Play { tracks: Arc::from(tracks.clone()), start: 1 }));
        let _ = until(&mut ch_a, |s| s.playback.is_playing()).await;
        core_a.send(Command::Playback(PlaybackCmd::SeekTo(Duration::from_millis(1200))));
        let _ =
            until(&mut ch_a, |s| s.playback.clock.at(Instant::now()) >= Duration::from_millis(1150)).await;

        // 3) Core A connects with valid PIN and transfers playback to Core B.
        core_a.send(Command::Connect(ConnectCmd::ConnectDirect {
            id: b_id,
            name: "Core B".into(),
            kind: DeviceKind::Desktop,
            addr: b_addr,
            pin: Some(b_pin),
            transfer: true,
        }));

        // Core A pauses locally and switches to controlling Core B.
        let _ = until(&mut ch_a, |s| {
            s.playback.state == PlaybackState::Paused && s.connect.is_controlling_remote()
        })
        .await;

        // Core B starts playing the handed-off queue at exact index 1 & >= 1200 ms.
        let b_playing = until(&mut ch_b, |s| {
            s.playback.is_playing()
                && s.playback.queue.position() == Some(1)
                && s.playback.queue.current().is_some_and(|t| t.id == t2.id)
                && s.playback.clock.at(Instant::now()) >= Duration::from_millis(1150)
        })
        .await;
        assert_eq!(b_playing.playback.queue.len(), 2);

        // Core A sees Core B's remote state.
        let a_remote = until(&mut ch_a, |s| {
            s.connect
                .target
                .as_ref()
                .is_some_and(|t| t.playing && t.track.as_ref().is_some_and(|tr| tr.id == t2.id))
        })
        .await;
        assert_eq!(a_remote.connect.target.as_ref().unwrap().queue_index, Some(1));

        // 4) Remote control commands from Core A drive Core B (Volume + PlayAt(0) + Pause).
        core_a.send(Command::Playback(PlaybackCmd::Volume(0.42)));
        core_a.send(Command::Playback(PlaybackCmd::PlayAt(0)));
        let _ = until(&mut ch_b, |s| {
            (s.playback.volume - 0.42).abs() < 0.01
                && s.playback.queue.position() == Some(0)
                && s.playback.is_playing()
        })
        .await;
        let _ = until(&mut ch_a, |s| {
            s.connect
                .target
                .as_ref()
                .is_some_and(|t| t.queue_index == Some(0) && (t.volume - 0.42).abs() < 0.01)
        })
        .await;

        // 5) Transfer back from Core B to Core A (`ReturnToThisDevice`).
        core_a.send(Command::Connect(ConnectCmd::ReturnToThisDevice));
        let _ = until(&mut ch_b, |s| s.playback.state == PlaybackState::Paused).await;
        let a_resumed = until(&mut ch_a, |s| {
            !s.connect.is_controlling_remote()
                && s.playback.is_playing()
                && s.playback.queue.position() == Some(0)
                && s.playback.queue.current().is_some_and(|t| t.id == t1.id)
        })
        .await;
        assert_eq!(a_resumed.playback.queue.len(), 2);

        let _ = core_a.shutdown().await;
        let _ = core_b.shutdown().await;
        cleanup_dir(&dir_a);
        cleanup_dir(&dir_b);
    }

    #[tokio::test]
    async fn loopback_account_auth_accepts_same_account_and_rejects_mismatch() {
        let t1 = sample_track(1);
        let (core_a, dir_a) = setup_core("acct_a", std::slice::from_ref(&t1));
        let (core_b, dir_b) = setup_core("acct_b", std::slice::from_ref(&t1));
        let mut ch_a = core_a.changes();
        let mut ch_b = core_b.changes();

        let clerk =
            ClerkApp { issuer: "https://example.clerk.accounts.dev".into(), port: 0, session_file: None };
        core_a.send(Command::Social(SocialCmd::Adopt {
            session: Session::for_tests(clerk.clone()),
            me: Me { user_id: "user_alice".into(), admin: false, profile: None },
        }));
        core_b.send(Command::Social(SocialCmd::Adopt {
            session: Session::for_tests(clerk.clone()),
            me: Me { user_id: "user_bob".into(), admin: false, profile: None },
        }));
        let _ = until(&mut ch_a, |s| s.connect.this_device.pin.is_none()).await;
        let _ = until(&mut ch_b, |s| s.connect.this_device.pin.is_none()).await;

        let lo = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        core_a.send(Command::Connect(ConnectCmd::Start {
            bind_addr: lo,
            mdns: false,
            device_name: Some("Alice PC".into()),
        }));
        core_b.send(Command::Connect(ConnectCmd::Start {
            bind_addr: lo,
            mdns: false,
            device_name: Some("Bob Phone".into()),
        }));
        let _ = until(&mut ch_a, |s| s.connect.this_device.port.is_some()).await;
        let snap_b = until(&mut ch_b, |s| s.connect.this_device.port.is_some()).await;
        let b_id = snap_b.connect.this_device.id;
        let b_addr =
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), snap_b.connect.this_device.port.unwrap());

        // Mismatched accounts must reject automatic account auth.
        core_a.send(Command::Connect(ConnectCmd::ConnectDirect {
            id: b_id,
            name: "Bob Phone".into(),
            kind: DeviceKind::Mobile,
            addr: b_addr,
            pin: None,
            transfer: false,
        }));
        let err_snap = until(&mut ch_a, |s| !s.connect.events.is_empty()).await;
        assert!(err_snap.connect.events.back().is_some_and(|e| e.event.is_error()));
        assert!(!err_snap.connect.is_controlling_remote());

        // Matching account (`user_alice`) connects cleanly without a PIN.
        core_b.send(Command::Social(SocialCmd::Adopt {
            session: Session::for_tests(clerk),
            me: Me { user_id: "user_alice".into(), admin: false, profile: None },
        }));
        // Give host a moment to propagate SetIdentity before dialing.
        tokio::time::sleep(Duration::from_millis(80)).await;
        core_a.send(Command::Connect(ConnectCmd::ConnectDirect {
            id: b_id,
            name: "Alice Phone".into(),
            kind: DeviceKind::Mobile,
            addr: b_addr,
            pin: None,
            transfer: false,
        }));
        let connected = until(&mut ch_a, |s| s.connect.is_controlling_remote()).await;
        assert_eq!(connected.connect.target.as_ref().unwrap().id, b_id);

        let _ = core_a.shutdown().await;
        let _ = core_b.shutdown().await;
        cleanup_dir(&dir_a);
        cleanup_dir(&dir_b);
    }
}
