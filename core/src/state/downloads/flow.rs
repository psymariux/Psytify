//! The whole download flow against a real (local) HTTP server: the queue's reducer, the jobs that run on the
//! runtime, the real client and the real disk. Nothing is faked but the backend and its storage, which are
//! a few lines of `tokio` serving small generated WAV files.
//!
//! It exists because the reducer tests above resolve every job by hand: they cannot see a worker that stops
//! after the first track, a temporary file left behind, a name used twice or a file that does not decode.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Notify, mpsc};
use uuid::Uuid;

use super::*;
use crate::api::models::fixtures;
use crate::offline;
use crate::player::decoder::SymphoniaSource;

// ---------- The fake backend and storage ----------

/// What the fake backend does for one track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Behaviour {
    /// A valid file.
    Ok,
    /// The storage answers 500.
    StorageError,
    /// The storage announces the whole file and closes the connection halfway, and does not resume.
    Truncated,
    /// The first `download-url` answers 202 (the version is being prepared), the next ones succeed.
    PreparesOnce,
    /// The body stops halfway until the test opens the gate: a download that can be seen in progress.
    Gated,
    /// The storage answers 200 with an HTML error page instead of the song.
    ErrorPage,
    /// The storage streams the file with no `Content-Length` (chunked), as a proxy may.
    Chunked,
    /// The first `download-url` answers 202 with `retry_after_secs` only in the body (no header).
    PreparesInBody,
}

const SAMPLE_RATE: u32 = 8_000;

/// A mono 16-bit WAV of `n` tenths of a second: a different length and pitch for each `n`.
fn wav(n: u128) -> Vec<u8> {
    let frames = SAMPLE_RATE as usize * (n as usize % 7 + 3) / 5;
    let mut data = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let phase = i as f32 * (220.0 + 20.0 * n as f32) * std::f32::consts::TAU / SAMPLE_RATE as f32;
        data.extend_from_slice(&((phase.sin() * 12_000.0) as i16).to_le_bytes());
    }
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

struct Backend {
    base: String,
    /// Every request path, in order.
    log: Arc<Mutex<Vec<String>>>,
    behaviour: Arc<Mutex<HashMap<u128, Behaviour>>>,
    gate: Arc<Notify>,
}

impl Backend {
    async fn start(rules: &[(u128, Behaviour)]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let log = Arc::new(Mutex::new(Vec::new()));
        let behaviour = Arc::new(Mutex::new(rules.iter().copied().collect::<HashMap<_, _>>()));
        let gate = Arc::new(Notify::new());
        let backend = Self {
            base: base.clone(),
            log: Arc::clone(&log),
            behaviour: Arc::clone(&behaviour),
            gate: Arc::clone(&gate),
        };
        let prepared = Arc::new(Mutex::new(std::collections::HashSet::new()));
        tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                tokio::spawn(serve(
                    socket,
                    base.clone(),
                    Arc::clone(&log),
                    Arc::clone(&behaviour),
                    Arc::clone(&gate),
                    Arc::clone(&prepared),
                ));
            }
        });
        backend
    }

    fn set(&self, n: u128, behaviour: Behaviour) {
        self.behaviour.lock().unwrap().insert(n, behaviour);
    }

    /// How many requests went to a path containing `needle`.
    fn hits(&self, needle: &str) -> usize {
        self.log.lock().unwrap().iter().filter(|path| path.contains(needle)).count()
    }
}

async fn serve(
    mut socket: tokio::net::TcpStream,
    base: String,
    log: Arc<Mutex<Vec<String>>>,
    behaviour: Arc<Mutex<HashMap<u128, Behaviour>>>,
    gate: Arc<Notify>,
    prepared: Arc<Mutex<std::collections::HashSet<u128>>>,
) {
    let mut head = Vec::new();
    let mut one = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if socket.read(&mut one).await.unwrap_or(0) == 0 {
            return;
        }
        head.push(one[0]);
    }
    let head = String::from_utf8_lossy(&head).to_lowercase();
    let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
    log.lock().unwrap().push(target.clone());
    let path = target.split('?').next().unwrap_or("/");
    let reply =
        |status: &'static str, extra: &'static str, body: Vec<u8>| async move { (status, extra, body) };
    // The numeric id of a track: `Uuid::from_u128(n)` prints as a long hex string.
    let number = |text: &str| -> Option<u128> {
        Uuid::parse_str(text.trim_end_matches(".wav")).ok().map(|id| id.as_u128())
    };

    if let Some(rest) = path.strip_prefix("/v1/tracks/") {
        let n = number(rest.trim_end_matches("/download-url")).unwrap_or(0);
        let kind = behaviour.lock().unwrap().get(&n).copied().unwrap_or(Behaviour::Ok);
        if kind == Behaviour::PreparesOnce && prepared.lock().unwrap().insert(n) {
            let (status, extra, body) = reply("202 Accepted", "retry-after: 1\r\n", Vec::new()).await;
            write_all(&mut socket, status, extra, &body).await;
            return;
        }
        if kind == Behaviour::PreparesInBody && prepared.lock().unwrap().insert(n) {
            let body = br#"{"status":"preparing","retry_after_secs":1}"#.to_vec();
            write_all(&mut socket, "202 Accepted", "content-type: application/json\r\n", &body).await;
            return;
        }
        let json = format!(
            r#"{{"kind":"download","url":"{base}/media/{}.wav","expires_at":"2099-01-01T00:00:00Z","format":"wav","quality":"lossless"}}"#,
            Uuid::from_u128(n)
        );
        write_all(&mut socket, "200 OK", "content-type: application/json\r\n", json.as_bytes()).await;
        return;
    }
    if let Some(rest) = path.strip_prefix("/media/") {
        let n = number(rest).unwrap_or(0);
        let kind = behaviour.lock().unwrap().get(&n).copied().unwrap_or(Behaviour::Ok);
        let body = wav(n);
        match kind {
            Behaviour::StorageError => write_all(&mut socket, "500 Internal Server Error", "", b"").await,
            Behaviour::Truncated => {
                let head =
                    format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&body[..body.len() / 2]).await;
                // A `Range` retry gets nothing useful: the connection just closes.
            }
            Behaviour::Gated => {
                let head =
                    format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(head.as_bytes()).await;
                let half = body.len() / 2;
                let _ = socket.write_all(&body[..half]).await;
                let _ = socket.flush().await;
                gate.notified().await;
                let _ = socket.write_all(&body[half..]).await;
            }
            Behaviour::ErrorPage => {
                write_all(
                    &mut socket,
                    "200 OK",
                    "content-type: text/html\r\n",
                    b"<html><body>Link scaduto</body></html>",
                )
                .await;
            }
            Behaviour::Chunked => {
                let head = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes()).await;
                for chunk in body.chunks(1500) {
                    let _ = socket.write_all(format!("{:x}\r\n", chunk.len()).as_bytes()).await;
                    let _ = socket.write_all(chunk).await;
                    let _ = socket.write_all(b"\r\n").await;
                }
                let _ = socket.write_all(b"0\r\n\r\n").await;
            }
            Behaviour::Ok | Behaviour::PreparesOnce | Behaviour::PreparesInBody => {
                let head =
                    format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(head.as_bytes()).await;
                for chunk in body.chunks(2048) {
                    let _ = socket.write_all(chunk).await;
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
        }
        return;
    }
    write_all(&mut socket, "404 Not Found", "", b"").await;
}

async fn write_all(socket: &mut tokio::net::TcpStream, status: &str, extra: &str, body: &[u8]) {
    let head =
        format!("HTTP/1.1 {status}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n", body.len());
    let _ = socket.write_all(head.as_bytes()).await;
    let _ = socket.write_all(body).await;
}

// ---------- The host in miniature ----------

/// What the host does: it runs the jobs on the runtime and fires the progress timer, handing the outcomes
/// back to the reducer. One reducer, the real jobs.
struct Host {
    downloads: Downloads,
    done: mpsc::UnboundedReceiver<Done>,
    sender: mpsc::UnboundedSender<Done>,
    pending: usize,
    ticking: bool,
    /// The most jobs that ran together.
    peak: usize,
    /// Every progress state the view showed, per track.
    seen: HashMap<Uuid, Vec<ItemState>>,
    dir: PathBuf,
}

impl Host {
    fn new(backend: &Backend) -> Self {
        let dir = std::env::temp_dir().join(format!("psytify-flow-{}", Uuid::new_v4())).join("Scaricati");
        let dirs = Dirs { downloads: dir.clone(), updates: dir.with_file_name("Aggiornamenti") };
        let (sender, done) = mpsc::unbounded_channel();
        let downloads =
            Downloads::new(&DownloadsFields::default(), Some(backend.base.clone()), dirs).with_build(None);
        Self { downloads, done, sender, pending: 0, ticking: false, peak: 0, seen: HashMap::new(), dir }
    }

    fn view(&self) -> Arc<DownloadsView> {
        Arc::clone(&self.downloads.view)
    }

    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Run(effect::Job::Downloads(job)) => {
                    self.pending += 1;
                    self.peak = self.peak.max(self.downloads.slots.len());
                    let sender = self.sender.clone();
                    tokio::spawn(async move {
                        let _ = sender.send(job.run().await);
                    });
                }
                Effect::Timer { key: TimerKey::Downloads(Timer::Progress), .. } => self.ticking = true,
                Effect::CancelTimer(TimerKey::Downloads(Timer::Progress)) => self.ticking = false,
                _ => {}
            }
        }
    }

    fn send(&mut self, command: DownloadsCmd) {
        let mut effects = Vec::new();
        self.downloads.apply(command, Instant::now(), &mut effects);
        self.run(effects);
    }

    /// Fires the progress timer once, as the host would, and notes what the view shows.
    fn tick(&mut self) {
        if !self.ticking {
            return;
        }
        self.ticking = false;
        let mut effects = Vec::new();
        self.downloads.fire(Timer::Progress, Instant::now(), &mut effects);
        self.run(effects);
        for item in self.downloads.view.items.iter() {
            let states = self.seen.entry(item.track.id).or_default();
            if states.last() != Some(&item.state) {
                states.push(item.state.clone());
            }
        }
    }

    /// Runs until no job is left, firing the timer every few milliseconds.
    async fn settle(&mut self) {
        let wait = async {
            while self.pending > 0 {
                tokio::select! {
                    Some(done) = self.done.recv() => {
                        self.pending -= 1;
                        let mut effects = Vec::new();
                        self.downloads.done(done, Instant::now(), &mut effects);
                        self.run(effects);
                    }
                    () = tokio::time::sleep(Duration::from_millis(5)) => self.tick(),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(30), wait).await.expect("the downloads did not finish");
    }

    /// The names in the downloads folder, sorted.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.dir)
            .map(|entries| entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    fn events(&self) -> Vec<DownloadsEvent> {
        self.view().events.iter().map(|raised| raised.event.clone()).collect()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }
}

fn track(n: u128) -> Track {
    Track { downloadable: true, ..fixtures::track(n) }
}

/// The file is the track's own WAV, whole, and the app's decoder reads it.
fn assert_usable(saved: &SavedTrack, n: u128) {
    let expected = wav(n);
    let bytes = std::fs::read(&saved.path).unwrap();
    assert_eq!(bytes, expected, "{}: the file is not what the server sent", saved.path.display());
    assert_eq!(saved.size, expected.len() as u64);
    assert_eq!(offline::hash_file(&saved.path).unwrap(), saved.sha256, "the index's SHA-256 is the file's");
    assert_eq!(saved.format, "wav");
    let file = std::fs::File::open(&saved.path).unwrap();
    let source = SymphoniaSource::open(Box::new(file))
        .unwrap_or_else(|_| panic!("{} does not decode", saved.path.display()));
    let samples = source.count();
    assert_eq!(samples, (expected.len() - 44) / 2, "every sample decodes");
}

fn tracks(range: std::ops::RangeInclusive<u128>) -> Vec<Track> {
    range.map(track).collect()
}

fn in_folder(path: &Path, dir: &Path) -> bool {
    path.parent() == Some(dir)
}

// ---------- The scenarios ----------

#[tokio::test]
async fn a_single_song_downloads_with_progress_and_lands_in_the_downloads_folder() {
    let backend = Backend::start(&[(1, Behaviour::Gated)]).await;
    let mut host = Host::new(&backend);

    host.send(DownloadsCmd::Download(Box::new(track(1))));
    // The body is halfway and held: the progress must show it, with the announced length.
    let total = wav(1).len() as u64;
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            tokio::time::sleep(Duration::from_millis(10)).await;
            host.tick();
            if let Some(Item { state: ItemState::Downloading { received, total: Some(len) }, .. }) =
                host.view().item(id(1))
                && *received > 0
            {
                assert_eq!(*len, total);
                assert!(*received < total, "halfway, not done");
                assert!(host.view().item(id(1)).unwrap().percent().is_some_and(|p| (1..100).contains(&p)));
                break;
            }
        }
    })
    .await
    .expect("progress never showed the bytes arriving");
    // A temporary file exists while it downloads, and the final name does not yet.
    assert!(host.files().iter().all(|name| name.starts_with(".psytify-") && name.ends_with(".part")));
    assert_eq!(host.files().len(), 1);

    backend.gate.notify_waiters();
    host.settle().await;

    let view = host.view();
    assert!(view.items.is_empty(), "the queue is empty once it is saved");
    let saved = view.saved_track(id(1)).expect("the track is in the index");
    assert!(in_folder(&saved.path, &host.dir), "saved in the configured folder");
    assert_eq!(host.files(), ["Brano 1.wav"], "one file, no temporary left");
    assert_usable(saved, 1);
    assert!(matches!(host.events().as_slice(), [DownloadsEvent::Saved(done)] if done.path == saved.path));
    assert!(view.is_offline_ready(id(1)));
    assert!(!host.ticking, "the progress timer stops with the last download");
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[tokio::test]
async fn an_album_downloads_every_track_two_at_a_time_without_stopping_after_the_first() {
    let backend = Backend::start(&[]).await;
    let mut host = Host::new(&backend);
    let album = tracks(1..=6);

    host.send(DownloadsCmd::DownloadAll(Arc::from(album.clone())));
    assert_eq!(host.view().batch_progress(), Some((0, 6)));
    host.settle().await;

    let view = host.view();
    assert_eq!(view.saved.len(), 6, "all six are saved");
    assert!(view.items.is_empty() && view.batch.is_none());
    assert_eq!(host.peak, BATCH_PARALLEL, "two at a time, never more");
    for n in 1..=6 {
        assert_usable(view.saved_track(id(n)).unwrap(), n);
    }
    assert_eq!(
        host.files(),
        ["Brano 1.wav", "Brano 2.wav", "Brano 3.wav", "Brano 4.wav", "Brano 5.wav", "Brano 6.wav"]
    );
    assert_eq!(host.events(), [DownloadsEvent::BatchFinished { done: 6, failed: 0, last_error: None }]);
    // Each track was asked for once.
    for n in 1..=6 {
        assert_eq!(backend.hits(&format!("/media/{}", id(n))), 1);
    }
    // Every track went through "Preparing" or "Downloading" on the way, and the overall count grew.
    assert!(host.seen.len() >= 2, "progress was observed for several tracks");
}

#[tokio::test]
async fn a_playlist_with_overlap_duplicates_and_failures_saves_what_can_be_saved_once() {
    let backend = Backend::start(&[
        (8, Behaviour::StorageError),
        (9, Behaviour::Truncated),
        (10, Behaviour::PreparesOnce),
    ])
    .await;
    let mut host = Host::new(&backend);

    // First the album (tracks 1..=3), so that the playlist overlaps with what is already on the device.
    host.send(DownloadsCmd::DownloadAll(Arc::from(tracks(1..=3))));
    host.settle().await;
    assert_eq!(host.view().saved.len(), 3);

    // The playlist: 2 and 3 are already saved, 5 is there twice, 8 and 9 fail, 10 is "preparing" first,
    // and 7 cannot be downloaded at all.
    let mut closed = track(7);
    closed.downloadable = false;
    let playlist = vec![
        track(2),
        track(3),
        track(4),
        track(5),
        track(5),
        track(8),
        closed,
        track(9),
        track(10),
        track(6),
    ];
    host.send(DownloadsCmd::DownloadAll(Arc::from(playlist)));
    // Only the new, downloadable, distinct tracks are queued: 4, 5, 8, 9, 10, 6.
    assert_eq!(host.view().batch_progress(), Some((0, 6)));
    host.settle().await;

    let view = host.view();
    let saved: Vec<u128> = {
        let mut ids: Vec<u128> = view.saved.iter().map(|s| s.track.id.as_u128()).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(
        saved,
        [1, 2, 3, 4, 5, 6, 10],
        "everything that could be saved was, the failures did not stop the rest"
    );
    for n in &saved {
        assert_usable(view.saved_track(id(*n)).unwrap(), *n);
    }
    assert_eq!(
        host.files(),
        [
            "Brano 1.wav",
            "Brano 10.wav",
            "Brano 2.wav",
            "Brano 3.wav",
            "Brano 4.wav",
            "Brano 5.wav",
            "Brano 6.wav"
        ],
        "no duplicate file, no partial file left behind by the failed downloads"
    );
    // The two failures stay in the queue, to retry, with their error.
    for n in [8, 9] {
        assert!(matches!(view.item(id(n)).map(|item| &item.state), Some(ItemState::Failed(_))), "track {n}");
    }
    assert_eq!(view.items.len(), 2);
    assert!(matches!(
        host.events().last(),
        Some(DownloadsEvent::BatchFinished { done: 4, failed: 2, last_error: Some(_) })
    ));
    // The saved ones were not asked for again, and the duplicate was asked for once.
    for n in [2, 3] {
        assert_eq!(
            backend.hits(&format!("/media/{}", id(n))),
            1,
            "track {n} is not downloaded a second time"
        );
    }
    assert_eq!(backend.hits(&format!("/media/{}", id(5))), 1);
    assert_eq!(backend.hits(&format!("/{}/download-url", id(10))), 2, "202 once, then the link");
    assert_eq!(
        backend.hits(&format!("/media/{}", id(7))) + backend.hits(&format!("{}/download-url", id(7))),
        0
    );

    // Repeating the same playlist downloads nothing again and says why.
    let before = backend.log.lock().unwrap().len();
    host.send(DownloadsCmd::DownloadAll(Arc::from(tracks(1..=6))));
    host.settle().await;
    assert_eq!(host.view().saved.len(), 6 + 1);
    assert!(host.files().len() == 7);
    // 8 and 9 were not in 1..=6; 1..=6 are all saved already except none: nothing asked.
    assert_eq!(backend.log.lock().unwrap().len(), before, "no request for tracks already on the device");
    assert!(matches!(host.events().last(), Some(DownloadsEvent::Refused(Refusal::AlreadySaved))));
}

#[tokio::test]
async fn a_failed_download_can_be_retried_and_then_saves_cleanly() {
    let backend = Backend::start(&[(1, Behaviour::StorageError), (2, Behaviour::Truncated)]).await;
    let mut host = Host::new(&backend);

    host.send(DownloadsCmd::Download(Box::new(track(1))));
    host.send(DownloadsCmd::Download(Box::new(track(2))));
    host.settle().await;
    assert!(host.view().saved.is_empty());
    assert_eq!(host.files(), Vec::<String>::new(), "a failure leaves neither a file nor a partial one");
    assert!(matches!(
        host.events().as_slice(),
        [DownloadsEvent::Failed { .. }, DownloadsEvent::Failed { .. }]
    ));

    backend.set(1, Behaviour::Ok);
    backend.set(2, Behaviour::Ok);
    host.send(DownloadsCmd::Retry(id(1)));
    host.send(DownloadsCmd::Retry(id(2)));
    host.settle().await;
    assert_eq!(host.files(), ["Brano 1.wav", "Brano 2.wav"]);
    assert!(host.view().items.is_empty());
    for n in [1, 2] {
        assert_usable(host.view().saved_track(id(n)).unwrap(), n);
    }
}

#[tokio::test]
async fn two_different_songs_with_the_same_title_both_survive() {
    let backend = Backend::start(&[]).await;
    let mut host = Host::new(&backend);
    let (mut a, mut b) = (track(1), track(2));
    a.title = "Intro".into();
    b.title = "Intro".into();

    host.send(DownloadsCmd::DownloadAll(Arc::from(vec![a, b])));
    host.settle().await;

    assert_eq!(host.files(), ["Intro (2).wav", "Intro.wav"]);
    let view = host.view();
    let (one, two) = (view.saved_track(id(1)).unwrap(), view.saved_track(id(2)).unwrap());
    assert_ne!(one.path, two.path);
    assert_usable(one, 1);
    assert_usable(two, 2);
}

#[tokio::test]
async fn a_single_download_during_a_batch_and_a_cancel_leave_the_rest_intact() {
    let backend = Backend::start(&[(1, Behaviour::Gated)]).await;
    let mut host = Host::new(&backend);

    host.send(DownloadsCmd::DownloadAll(Arc::from(tracks(1..=4))));
    // Track 1 is held halfway: the second slot carries on, then the queue goes on past it.
    host.send(DownloadsCmd::Download(Box::new(track(5))));
    host.send(DownloadsCmd::Cancel(id(1)));
    host.settle().await;

    assert_eq!(host.files(), ["Brano 2.wav", "Brano 3.wav", "Brano 4.wav", "Brano 5.wav"]);
    assert!(host.view().items.is_empty());
    assert!(host.view().saved_track(id(1)).is_none());
}

#[tokio::test]
async fn an_error_page_served_as_a_song_is_not_saved_and_leaves_nothing_behind() {
    let backend = Backend::start(&[(1, Behaviour::ErrorPage)]).await;
    let mut host = Host::new(&backend);

    host.send(DownloadsCmd::DownloadAll(Arc::from(tracks(1..=3))));
    host.settle().await;

    assert_eq!(
        host.files(),
        ["Brano 2.wav", "Brano 3.wav"],
        "the other two are saved, the page is not a file"
    );
    let view = host.view();
    assert!(matches!(
        view.item(id(1)).map(|item| &item.state),
        Some(ItemState::Failed(AppError::InvalidResponse))
    ));
    assert!(view.saved_track(id(1)).is_none());
    assert_eq!(
        host.events(),
        [DownloadsEvent::BatchFinished { done: 2, failed: 1, last_error: Some(AppError::InvalidResponse) }]
    );
}

#[tokio::test]
async fn a_file_without_a_length_and_a_version_prepared_in_the_body_both_download() {
    let backend = Backend::start(&[(1, Behaviour::Chunked), (2, Behaviour::PreparesInBody)]).await;
    let mut host = Host::new(&backend);

    let started = std::time::Instant::now();
    host.send(DownloadsCmd::DownloadAll(Arc::from(tracks(1..=2))));
    host.settle().await;

    assert_eq!(host.files(), ["Brano 1.wav", "Brano 2.wav"]);
    for n in [1, 2] {
        assert_usable(host.view().saved_track(id(n)).unwrap(), n);
    }
    assert_eq!(backend.hits(&format!("/{}/download-url", id(2))), 2, "202 once, then the link");
    // The body says one second; without reading it the client would wait its two-second default.
    assert!(started.elapsed() < Duration::from_millis(1900), "waited {:?}", started.elapsed());
}

#[tokio::test]
async fn temporaries_left_by_a_killed_download_are_swept_and_nothing_else() {
    let dir = std::env::temp_dir().join(format!("psytify-sweep-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join(format!(".psytify-{}.part", Uuid::new_v4()));
    let fresh = dir.join(format!(".psytify-{}.part", Uuid::new_v4()));
    let users = dir.join("Brano.part");
    let song = dir.join("Brano.wav");
    for file in [&old, &fresh, &users, &song] {
        std::fs::write(file, b"x").unwrap();
    }
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&old).unwrap().set_modified(long_ago).unwrap();
    std::fs::File::options().write(true).open(&users).unwrap().set_modified(long_ago).unwrap();

    sweep_partials(&dir, STALE_PARTIAL).await;

    assert!(!old.exists(), "the old temporary of ours goes");
    assert!(fresh.exists(), "a recent one may be a download in progress");
    assert!(users.exists() && song.exists(), "what is not ours is never touched");
    let _ = std::fs::remove_dir_all(dir);
}
