//! Discord Rich Presence: «Sta ascoltando Psytify» with track, artist, cover and time, on the
//! user's Discord profile. It talks to the Discord app open on the same computer through
//! its local channel (IPC), with no external crate: Unix socket `discord-ipc-N` on Linux and macOS,
//! named pipe `\\.\pipe\discord-ipc-N` on Windows. There is none on Android.
//!
//! The protocol: each message is an opcode and a length (u32 little-endian) followed by JSON.
//! First the handshake with the Application ID of the Discord app «Psytify» (answered by `READY`,
//! which names the user), then `SET_ACTIVITY` at each change. Everything happens on a dedicated
//! thread: the interface only sends the wanted activity on a channel and never waits for Discord.
//! If Discord is not open, or goes away, the thread retries with a growing pause (5 s up to 60 s).
//! What it knows about the link is reported as a [`DiscordStatus`], only when it changes.
//! Setup of the Discord app: `docs/DISCORD.md`.

use std::io::{Read, Write};
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use uuid::Uuid;

/// First pause before retrying to reach Discord; it doubles up to [`RETRY_MAX`].
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(60);
/// With the link up and nothing to send the thread just sleeps.
const IDLE: Duration = Duration::from_secs(3600);
/// A Discord message bigger than this is not a valid reply.
const MAX_FRAME: usize = 64 * 1024;
const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;
/// Key of the image uploaded to the Discord app (Rich Presence art assets), used when the track has
/// no public cover.
pub const ASSET_KEY: &str = "psytify";
/// The «Scarica Psytify» button. Discord shows buttons only to the other people, never in the
/// user's own client.
pub const DOWNLOAD_LABEL: &str = "Scarica Psytify";
pub const DOWNLOAD_URL: &str = "https://github.com/psymariux/Psytify/releases/latest";

/// What the thread knows about the link with Discord.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DiscordStatus {
    /// Started, no answer yet.
    #[default]
    Searching,
    /// No Discord channel found, or it went away: it keeps trying.
    NotRunning,
    /// Connected; the user's name when Discord said it.
    Connected(Option<String>),
    /// Discord refused the Application ID.
    Rejected,
}

/// What to show on Discord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// Cover, only if it is a public address (see [`is_public_cover`]).
    pub cover_url: Option<String>,
    /// Start and end of the track in milliseconds from the epoch; `None` when paused.
    pub span: Option<(u64, u64)>,
    pub track_id: Uuid,
    pub audio_format: String,
    pub quality_label: Option<String>,
    pub listen_url: Option<String>,
    pub mode_label: Option<String>,
}

/// Discord downloads `large_image` itself, so it must be a plain public https address: our own
/// `/v1/cover` addresses carry a signed token that would leak and expire.
pub fn is_public_cover(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(['?', '#']) && !url.contains("/v1/")
}

/// Returns `https://<host[:port]>` if `api_base_url` is a public `https://` non-localhost URL.
pub fn public_listen_base(api_base_url: &str) -> Option<String> {
    let trimmed = api_base_url.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?;
    if !is_public_host(host) {
        return None;
    }
    Some(match parsed.port() {
        Some(port) => format!("https://{host}:{port}"),
        None => format!("https://{host}"),
    })
}

/// `true` if `url` is a valid public `https://` URL (non-localhost, non-private IP).
pub fn is_public_https_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.contains(char::is_whitespace) {
        return false;
    }
    let Ok(parsed) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    parsed.scheme() == "https" && parsed.host_str().is_some_and(is_public_host)
}

fn is_public_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    !lower.is_empty()
        && lower != "localhost"
        && !lower.ends_with(".localhost")
        && !lower.ends_with(".local")
        && !lower.starts_with("127.")
        && !lower.starts_with("10.")
        && !lower.starts_with("192.168.")
        && lower != "0.0.0.0"
        && lower != "[::1]"
        && lower != "::1"
}

/// Maximum URL length accepted by Discord Rich Presence buttons.
const MAX_BUTTON_URL_LEN: usize = 512;

/// Builds a public share URL `<share_base>/listen?track=<id>[&t=<start_ms>]&title=...&artist=...[&cover=...]`.
/// Drops optional fields if needed to stay within Discord's 512-char button URL limit.
pub fn build_listen_url(
    share_base_url: &str,
    track_id: Uuid,
    start_epoch_ms: Option<u64>,
    title: &str,
    artist: &str,
    cover_url: Option<&str>,
) -> Option<String> {
    let base = public_listen_base(share_base_url)?;
    let endpoint = format!("{base}/listen");
    let public_cover = cover_url.filter(|u| is_public_cover(u));

    let assemble = |t_title: &str, t_artist: &str, t_cover: Option<&str>| -> Option<String> {
        let mut url = reqwest::Url::parse(&endpoint).ok()?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("track", &track_id.to_string());
            if let Some(ms) = start_epoch_ms {
                pairs.append_pair("t", &ms.to_string());
            }
            if !t_title.is_empty() {
                pairs.append_pair("title", t_title);
            }
            if !t_artist.is_empty() {
                pairs.append_pair("artist", t_artist);
            }
            if let Some(cover) = t_cover {
                pairs.append_pair("cover", cover);
            }
        }
        Some(url.into())
    };

    if let Some(full) = assemble(title, artist, public_cover)
        && full.len() <= MAX_BUTTON_URL_LEN
    {
        return Some(full);
    }
    if let Some(no_cover) = assemble(title, artist, None)
        && no_cover.len() <= MAX_BUTTON_URL_LEN
    {
        return Some(no_cover);
    }
    let short_title: String = title.chars().take(40).collect();
    let short_artist: String = artist.chars().take(40).collect();
    if let Some(trimmed) = assemble(&short_title, &short_artist, None)
        && trimmed.len() <= MAX_BUTTON_URL_LEN
    {
        return Some(trimmed);
    }
    assemble("", "", None)
}

/// Builds a public Jam invite URL `<share_base>/jam?code=<code>`.
pub fn build_jam_url(share_base_url: &str, code: &str) -> Option<String> {
    let base = public_listen_base(share_base_url)?;
    let code = code.trim();
    if code.is_empty() {
        return None;
    }
    let mut url = reqwest::Url::parse(&format!("{base}/jam")).ok()?;
    url.query_pairs_mut().append_pair("code", code);
    let out: String = url.into();
    (out.len() <= MAX_BUTTON_URL_LEN).then_some(out)
}

/// Human-readable quality label for Discord Rich Presence.
pub fn format_quality_label(audio_format: &str, lossless_tier: bool) -> String {
    match (audio_format.trim().to_ascii_lowercase().as_str(), lossless_tier) {
        ("flac", true) => "FLAC Lossless".to_owned(),
        ("wav", true) => "WAV Lossless".to_owned(),
        ("alac", true) => "ALAC Lossless".to_owned(),
        ("aiff", true) => "AIFF Lossless".to_owned(),
        ("mp3", _) => "MP3 320k".to_owned(),
        ("ogg", _) => "Ogg Vorbis".to_owned(),
        ("m4a" | "aac", _) | (_, false) => "AAC 256k".to_owned(),
        (other, true) if !other.is_empty() => format!("{} Lossless", other.to_ascii_uppercase()),
        _ => "Lossless".to_owned(),
    }
}

impl Activity {
    /// Track playing from the position and the duration: Discord shows the time running.
    pub fn playing(
        title: &str,
        artist: &str,
        album: Option<&str>,
        cover_url: Option<&str>,
        position: Duration,
        duration: Duration,
    ) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self::playing_at(title, artist, album, cover_url, position, duration, now)
    }

    /// Attaches rich Psytify metadata (`track_id`, `audio_format`, `quality_label`, `listen_url`,
    /// `mode_label`). If `listen_url` is a `/listen?track=...` URL without `&t=`, appends `&t=<start_ms>`.
    #[must_use]
    pub fn with_metadata(
        mut self,
        track_id: Uuid,
        audio_format: impl Into<String>,
        quality_label: Option<String>,
        listen_url: Option<String>,
        mode_label: Option<String>,
    ) -> Self {
        self.track_id = track_id;
        self.audio_format = audio_format.into();
        self.quality_label = quality_label;
        self.listen_url = listen_url.filter(|url| is_public_https_url(url)).map(|url| {
            if url.contains("track=")
                && !url.contains("&t=")
                && !url.contains("?t=")
                && let Some((start_ms, _)) = self.span
            {
                append_start_timestamp(&url, start_ms)
            } else {
                url
            }
        });
        self.mode_label = mode_label;
        self
    }

    fn playing_at(
        title: &str,
        artist: &str,
        album: Option<&str>,
        cover_url: Option<&str>,
        position: Duration,
        duration: Duration,
        now: Duration,
    ) -> Self {
        let start = now.saturating_sub(position);
        let millis = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        Self {
            title: title.to_owned(),
            artist: artist.to_owned(),
            album: album.map(str::to_owned),
            cover_url: cover_url.filter(|url| is_public_cover(url)).map(str::to_owned),
            span: (!duration.is_zero()).then(|| (millis(start), millis(start + duration))),
            track_id: Uuid::nil(),
            audio_format: String::new(),
            quality_label: None,
            listen_url: None,
            mode_label: None,
        }
    }

    /// The JSON of `SET_ACTIVITY`. Discord wants texts from 2 to 128 characters.
    fn to_json(&self) -> Value {
        let text = |value: &str| {
            let mut value: String = value.chars().take(128).collect();
            while value.chars().count() < 2 {
                value.push(' ');
            }
            value
        };
        let large_text = match (self.album.as_deref(), self.quality_label.as_deref()) {
            (Some(album), Some(quality)) => format!("{album} · {quality}"),
            (Some(album), None) => album.to_owned(),
            (None, Some(quality)) => format!("Psytify · {quality}"),
            (None, None) => "Psytify".to_owned(),
        };
        let small_text = match (self.mode_label.as_deref(), self.quality_label.as_deref()) {
            (Some(mode), _) if mode.starts_with("Psytify") => mode.to_owned(),
            (Some(mode), _) => format!("Psytify · {mode}"),
            (None, Some(quality)) => format!("Psytify · {quality}"),
            (None, None) => "Psytify".to_owned(),
        };
        let mut buttons = Vec::new();
        if let Some(listen_url) = self.listen_url.as_deref().filter(|url| is_public_https_url(url)) {
            let label = if listen_url.contains("?jam=")
                || listen_url.contains("/jam?")
                || listen_url.contains("/jam/")
                || self.mode_label.as_deref().is_some_and(|m| m.starts_with("Jam"))
            {
                "Unisciti alla Jam"
            } else {
                "Ascolta dallo stesso punto"
            };
            buttons.push(json!({"label": label, "url": listen_url}));
        }
        buttons.push(json!({"label": DOWNLOAD_LABEL, "url": DOWNLOAD_URL}));
        let mut activity = json!({
            // 2 = «Sta ascoltando».
            "type": 2,
            // 1 = display state (artist) in status summary.
            "status_display_type": 1,
            "details": text(&self.title),
            "state": text(&self.artist),
            "assets": {
                "large_image": self.cover_url.as_deref().unwrap_or(ASSET_KEY),
                "large_text": text(&large_text),
                "small_image": ASSET_KEY,
                "small_text": text(&small_text),
            },
            "buttons": buttons,
        });
        if let Some((start, end)) = self.span {
            activity["timestamps"] = json!({"start": start, "end": end});
        }
        activity
    }
}

fn append_start_timestamp(url: &str, start_ms: u64) -> String {
    if let Ok(mut parsed) = reqwest::Url::parse(url) {
        let pairs: Vec<(String, String)> =
            parsed.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        parsed.set_query(None);
        {
            let mut qp = parsed.query_pairs_mut();
            let mut inserted = false;
            for (k, v) in &pairs {
                qp.append_pair(k, v);
                if k == "track" && !inserted {
                    qp.append_pair("t", &start_ms.to_string());
                    inserted = true;
                }
            }
            if !inserted {
                qp.append_pair("t", &start_ms.to_string());
            }
        }
        let candidate: String = parsed.into();
        if candidate.len() <= MAX_BUTTON_URL_LEN {
            return candidate;
        }
    }
    url.to_owned()
}

/// Where the thread looks for Discord, and how long it waits: replaced by the tests.
#[derive(Debug, Clone)]
struct Setup {
    /// Unix: the folders that may hold `discord-ipc-N`.
    #[cfg(unix)]
    dirs: Vec<PathBuf>,
    retry_first: Duration,
    retry_max: Duration,
}

impl Setup {
    fn system() -> Self {
        Self {
            #[cfg(unix)]
            dirs: system_dirs(),
            retry_first: RETRY_FIRST,
            retry_max: RETRY_MAX,
        }
    }
}

/// The places where Discord opens its channel: the runtime folder, and those of Flatpak and Snap.
#[cfg(unix)]
fn system_dirs() -> Vec<PathBuf> {
    let base = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .find_map(std::env::var_os)
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    let mut dirs = vec![
        base.clone(),
        base.join("app/com.discordapp.Discord"),
        base.join("app/com.discordapp.DiscordCanary"),
        base.join("snap.discord"),
    ];
    if base != std::path::Path::new("/tmp") {
        dirs.push(PathBuf::from("/tmp"));
    }
    dirs
}

/// The link to Discord. Closing it (drop) stops the thread and removes the activity.
pub struct Presence {
    sender: Sender<Option<Activity>>,
}

impl std::fmt::Debug for Presence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Presence")
    }
}

/// Where the thread reports its status.
type Report = Box<dyn Fn(DiscordStatus) + Send>;

impl Presence {
    /// Starts the thread for the Discord app `app_id`. `None` if the id is not a number or the thread
    /// does not start.
    pub fn start(app_id: &str, report: impl Fn(DiscordStatus) + Send + 'static) -> Option<Self> {
        Self::start_with(app_id, Setup::system(), Box::new(report))
    }

    fn start_with(app_id: &str, setup: Setup, report: Report) -> Option<Self> {
        let app_id = app_id.trim();
        if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (sender, receiver) = mpsc::channel();
        let app_id = app_id.to_owned();
        std::thread::Builder::new()
            .name("discord".into())
            .spawn(move || run(&app_id, &receiver, &setup, &*report))
            .ok()?;
        Some(Self { sender })
    }

    /// The activity to show, or none. Does not block.
    pub fn set(&self, activity: Option<Activity>) {
        let _ = self.sender.send(activity);
    }
}

fn run(app_id: &str, receiver: &Receiver<Option<Activity>>, setup: &Setup, report: &dyn Fn(DiscordStatus)) {
    let mut last: Option<DiscordStatus> = None;
    let mut say = |status: DiscordStatus| {
        if last.as_ref() != Some(&status) {
            report(status.clone());
            last = Some(status);
        }
    };
    let mut connection: Option<Connection> = None;
    let mut wanted: Option<Activity> = None;
    // `true` until the last wanted activity has reached Discord.
    let mut dirty = false;
    let mut retry = setup.retry_first;
    // The first attempt is at once.
    let mut next_try = Instant::now();
    loop {
        let wait =
            if connection.is_some() { IDLE } else { next_try.saturating_duration_since(Instant::now()) };
        match receiver.recv_timeout(wait) {
            Ok(activity) => {
                // They arrive in bursts (skips, track changes): the last one counts.
                wanted = receiver.try_iter().last().unwrap_or(activity);
                dirty = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(mut connection) = connection.take() {
                    let _ = connection.set_activity(None);
                    let _ = connection.write_frame(OP_CLOSE, &json!({}));
                }
                return;
            }
        }
        if connection.is_none() && Instant::now() >= next_try {
            match Connection::open(app_id, setup) {
                Ok((open, user)) => {
                    connection = Some(open);
                    retry = setup.retry_first;
                    say(DiscordStatus::Connected(user));
                    // A fresh link shows what plays now; with nothing to show there is nothing to clear.
                    dirty = wanted.is_some();
                }
                Err(Refused::Id) => {
                    say(DiscordStatus::Rejected);
                    next_try = Instant::now() + setup.retry_max;
                }
                Err(Refused::Absent) => {
                    say(DiscordStatus::NotRunning);
                    next_try = Instant::now() + retry;
                    retry = (retry * 2).min(setup.retry_max);
                }
            }
        }
        if !dirty {
            continue;
        }
        let Some(open) = connection.as_mut() else { continue };
        match open.set_activity(wanted.as_ref()) {
            Ok(()) => dirty = false,
            // Discord closed or restarted: it reopens soon.
            Err(_) => {
                connection = None;
                say(DiscordStatus::NotRunning);
                next_try = Instant::now() + setup.retry_first;
            }
        }
    }
}

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = std::fs::File;

/// Why the link did not open.
enum Refused {
    /// No channel, or it did not answer.
    Absent,
    /// Discord closed the channel on the handshake: unknown Application ID.
    Id,
}

struct Connection {
    stream: Stream,
    nonce: u64,
}

impl Connection {
    #[cfg(unix)]
    fn connect(setup: &Setup) -> Option<Stream> {
        let paths =
            setup.dirs.iter().flat_map(|dir| (0..10).map(move |n| dir.join(format!("discord-ipc-{n}"))));
        let stream = paths.into_iter().find_map(|path| Stream::connect(path).ok())?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
        Some(stream)
    }

    #[cfg(windows)]
    fn connect(_setup: &Setup) -> Option<Stream> {
        (0..10).find_map(|n| {
            std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()
        })
    }

    /// The handshake. The first reply is `READY` (with the user); an unknown id closes the channel.
    fn open(app_id: &str, setup: &Setup) -> Result<(Self, Option<String>), Refused> {
        let mut connection = Self { stream: Self::connect(setup).ok_or(Refused::Absent)?, nonce: 0 };
        connection
            .write_frame(OP_HANDSHAKE, &json!({"v": 1, "client_id": app_id}))
            .map_err(|_| Refused::Absent)?;
        let (op, body) = connection.read_frame().map_err(|_| Refused::Absent)?;
        match op {
            OP_FRAME => {
                let ready: Value = serde_json::from_slice(&body).unwrap_or_default();
                if ready["evt"] == "ERROR" {
                    return Err(Refused::Id);
                }
                let user = ready["data"]["user"]["username"].as_str().map(str::to_owned);
                Ok((connection, user))
            }
            OP_CLOSE => Err(Refused::Id),
            _ => Err(Refused::Absent),
        }
    }

    fn set_activity(&mut self, activity: Option<&Activity>) -> std::io::Result<()> {
        self.nonce += 1;
        let nonce = self.nonce.to_string();
        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": {"pid": std::process::id(), "activity": activity.map(Activity::to_json)},
            "nonce": nonce,
        });
        self.write_frame(OP_FRAME, &payload)?;
        // Discord answers every command: the reply is read, so the channel does not fill up. Events
        // and pings in between are skipped.
        for _ in 0..8 {
            let (op, body) = self.read_frame()?;
            match op {
                OP_CLOSE => return Err(std::io::ErrorKind::ConnectionAborted.into()),
                OP_PING => self.write_frame(OP_PONG, &serde_json::from_slice(&body).unwrap_or_default())?,
                _ => {
                    let reply: Value = serde_json::from_slice(&body).unwrap_or_default();
                    // An `ERROR` reply (a refused activity) is not a broken link.
                    if reply["nonce"] == nonce.as_str() {
                        return Ok(());
                    }
                }
            }
        }
        Err(std::io::ErrorKind::InvalidData.into())
    }

    fn write_frame(&mut self, op: u32, payload: &Value) -> std::io::Result<()> {
        let body = payload.to_string();
        let len =
            u32::try_from(body.len()).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&len.to_le_bytes());
        frame.extend_from_slice(body.as_bytes());
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    fn read_frame(&mut self) -> std::io::Result<(u32, Vec<u8>)> {
        let mut header = [0u8; 8];
        self.stream.read_exact(&mut header)?;
        let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let len = usize::try_from(len).unwrap_or(usize::MAX);
        if len > MAX_FRAME {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0u8; len];
        self.stream.read_exact(&mut body)?;
        Ok((op, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(cover: Option<&str>) -> Activity {
        Activity::playing_at(
            "Low Tide",
            "Marea",
            Some("Banchi di sabbia"),
            cover,
            Duration::from_secs(30),
            Duration::from_secs(200),
            Duration::from_secs(1_000),
        )
    }

    #[test]
    fn a_playing_track_becomes_a_listening_activity_with_the_download_button() {
        let json = playing(Some("https://archive.org/services/img/marea")).to_json();
        assert_eq!(json["type"], 2);
        assert_eq!(json["status_display_type"], 1);
        assert_eq!((json["details"].as_str(), json["state"].as_str()), (Some("Low Tide"), Some("Marea")));
        assert_eq!(json["assets"]["large_image"], "https://archive.org/services/img/marea");
        assert_eq!(json["assets"]["large_text"], "Banchi di sabbia");
        assert_eq!(json["assets"]["small_image"], ASSET_KEY);
        assert_eq!(json["assets"]["small_text"], "Psytify");
        // Discord counts the time itself: start is the past, end is start + duration.
        assert_eq!(json["timestamps"], json!({"start": 970_000, "end": 1_170_000}));
        assert_eq!(json["buttons"], json!([{"label": "Scarica Psytify", "url": DOWNLOAD_URL}]));
    }

    #[test]
    fn rich_presence_emits_quality_mode_and_public_listen_buttons() {
        let id = Uuid::from_u128(42);
        let activity = playing(Some("https://archive.org/services/img/marea")).with_metadata(
            id,
            "flac",
            Some("FLAC Lossless".into()),
            Some(format!("https://music.psymariux.dev/listen?track={id}")),
            None,
        );
        let json = activity.to_json();
        assert_eq!(json["status_display_type"], 1);
        assert_eq!(json["assets"]["large_text"], "Banchi di sabbia · FLAC Lossless");
        assert_eq!(json["assets"]["small_image"], ASSET_KEY);
        assert_eq!(json["assets"]["small_text"], "Psytify · FLAC Lossless");
        assert_eq!(
            json["buttons"],
            json!([
                {
                    "label": "Ascolta dallo stesso punto",
                    "url": format!("https://music.psymariux.dev/listen?track={id}&t=970000")
                },
                {"label": "Scarica Psytify", "url": DOWNLOAD_URL}
            ])
        );

        let jam = playing(None).with_metadata(
            id,
            "m4a",
            Some("AAC 256k".into()),
            Some("https://music.psymariux.dev/listen?jam=K7QXM3".into()),
            Some("Jam · 3 persone".into()),
        );
        let jam_json = jam.to_json();
        assert_eq!(jam_json["assets"]["small_text"], "Psytify · Jam · 3 persone");
        assert_eq!(
            jam_json["buttons"][0],
            json!({"label": "Unisciti alla Jam", "url": "https://music.psymariux.dev/listen?jam=K7QXM3"})
        );

        // Localhost / non-https never emits button 1.
        assert_eq!(public_listen_base("http://127.0.0.1:8080"), None);
        assert_eq!(public_listen_base("https://localhost:8443"), None);
        assert_eq!(
            public_listen_base("https://music.psymariux.dev/"),
            Some("https://music.psymariux.dev".into())
        );

        // Share URL builders: proper escaping, public cover filtering, length cap, and <=32 char button labels.
        let url = build_listen_url(
            "https://sharemusic.psymariux.dev/",
            id,
            None,
            "A & B = C",
            "Artista",
            Some("https://backend.example/v1/cover?t=SIGNED"),
        )
        .expect("listen url");
        assert!(!url.contains("SIGNED"));
        assert!(url.contains("title=A+%26+B+%3D+C") || url.contains("title=A%20%26%20B%20%3D%20C"));
        let activity_with_meta = playing(None).with_metadata(id, "flac", None, Some(url), None);
        let built = activity_with_meta.to_json();
        let btns = built["buttons"].as_array().expect("buttons");
        assert_eq!(btns.len(), 2);
        for btn in btns {
            let label = btn["label"].as_str().expect("label");
            assert!(label.chars().count() <= 32, "button label too long: {label}");
            let btn_url = btn["url"].as_str().expect("url");
            assert!(btn_url.len() <= MAX_BUTTON_URL_LEN);
        }
        assert!(btns[0]["url"].as_str().is_some_and(|u| u.contains("&t=970000")));
        assert_eq!(
            build_jam_url("https://sharemusic.psymariux.dev", "K7QXM3").as_deref(),
            Some("https://sharemusic.psymariux.dev/jam?code=K7QXM3")
        );
    }

    #[test]
    fn only_a_plain_public_cover_goes_to_discord() {
        assert!(is_public_cover("https://archive.org/services/img/marea"));
        assert!(!is_public_cover("http://archive.org/x"));
        assert!(!is_public_cover("https://backend.example/v1/cover?t=SIGNED"));
        assert!(!is_public_cover("https://cdn.example/a.jpg?token=x"));
        for cover in [Some("https://backend.example/v1/cover?t=SIGNED"), None] {
            let json = playing(cover).to_json();
            assert_eq!(json["assets"]["large_image"], ASSET_KEY);
            assert!(!json.to_string().contains("SIGNED"));
        }
    }

    #[test]
    fn short_texts_are_padded_and_long_ones_cut() {
        let activity = Activity::playing("X", &"a".repeat(300), None, None, Duration::ZERO, Duration::ZERO);
        let json = activity.to_json();
        assert_eq!(json["details"], "X ");
        assert_eq!(json["state"].as_str().map(|s| s.chars().count()), Some(128));
        assert_eq!(json["assets"]["large_text"], "Psytify");
        assert!(json.get("timestamps").is_none());
    }

    #[test]
    fn only_numeric_application_ids_start_a_presence() {
        assert!(Presence::start("", |_| {}).is_none());
        assert!(Presence::start("not-a-number", |_| {}).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_unix_search_covers_runtime_flatpak_and_snap_folders() {
        let dirs = system_dirs();
        let ends = |tail: &str| dirs.iter().any(|d| d.ends_with(tail));
        assert!(ends("app/com.discordapp.Discord") && ends("snap.discord"));
    }

    #[cfg(unix)]
    mod ipc {
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::sync::mpsc::{Receiver, channel};

        use super::*;

        const WAIT: Duration = Duration::from_secs(5);

        fn dir(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!("psytify-discord-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("temp dir");
            dir
        }

        fn setup(dir: &std::path::Path) -> Setup {
            Setup {
                dirs: vec![dir.to_owned()],
                retry_first: Duration::from_millis(20),
                retry_max: Duration::from_millis(80),
            }
        }

        fn read(stream: &mut UnixStream) -> Option<(u32, Value)> {
            let mut header = [0u8; 8];
            stream.read_exact(&mut header).ok()?;
            let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
            let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
            let mut body = vec![0u8; len];
            stream.read_exact(&mut body).ok()?;
            Some((op, serde_json::from_slice(&body).unwrap_or_default()))
        }

        fn write(stream: &mut UnixStream, op: u32, value: &Value) {
            let body = value.to_string();
            let mut frame = op.to_le_bytes().to_vec();
            frame.extend((body.len() as u32).to_le_bytes());
            frame.extend(body.as_bytes());
            let _ = stream.write_all(&frame);
        }

        /// How the fake Discord behaves.
        #[derive(Clone, Copy)]
        struct Script {
            /// Close the channel on the handshake, as for an unknown id.
            reject: bool,
            /// Hang up after this many activity commands of the first connection, unanswered.
            hang_up_first: Option<usize>,
        }

        /// A fake Discord on `dir/discord-ipc-0`: every frame it receives goes to the channel.
        fn serve(dir: &std::path::Path, script: Script) -> Receiver<(u32, Value)> {
            let listener = UnixListener::bind(dir.join("discord-ipc-0")).expect("bind");
            let (frames, seen) = channel();
            std::thread::spawn(move || {
                let mut first = true;
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let Some(hello) = read(&mut stream) else { continue };
                    let _ = frames.send(hello);
                    if script.reject {
                        write(&mut stream, OP_CLOSE, &json!({"code": 4000, "message": "Invalid Client ID"}));
                        continue;
                    }
                    write(
                        &mut stream,
                        OP_FRAME,
                        &json!({"cmd": "DISPATCH", "evt": "READY", "data": {"user": {"username": "marea"}}}),
                    );
                    let mut commands = 0;
                    while let Some((op, value)) = read(&mut stream) {
                        let nonce = value["nonce"].clone();
                        let _ = frames.send((op, value));
                        commands += 1;
                        if first && script.hang_up_first.is_some_and(|n| commands >= n) {
                            break;
                        }
                        write(
                            &mut stream,
                            OP_FRAME,
                            &json!({"cmd": "SET_ACTIVITY", "evt": null, "nonce": nonce}),
                        );
                    }
                    first = false;
                }
            });
            seen
        }

        fn start(dir: &std::path::Path) -> (Presence, Receiver<DiscordStatus>) {
            let (statuses, seen) = channel();
            let presence = Presence::start_with(
                "123456789",
                setup(dir),
                Box::new(move |status| {
                    let _ = statuses.send(status);
                }),
            )
            .expect("starts");
            (presence, seen)
        }

        #[test]
        fn handshake_ready_and_activity_frames() {
            let dir = dir("frames");
            let frames = serve(&dir, Script { reject: false, hang_up_first: None });
            let (presence, statuses) = start(&dir);
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::Connected(Some("marea".into()))));
            let (op, hello) = frames.recv_timeout(WAIT).expect("handshake");
            assert_eq!((op, hello), (OP_HANDSHAKE, json!({"v": 1, "client_id": "123456789"})));

            presence.set(Some(playing(None)));
            let (op, command) = frames.recv_timeout(WAIT).expect("activity");
            assert_eq!(op, OP_FRAME);
            assert_eq!(command["cmd"], "SET_ACTIVITY");
            assert_eq!(command["args"]["pid"], std::process::id());
            assert_eq!(command["nonce"], "1");
            assert_eq!(command["args"]["activity"]["buttons"][0]["label"], "Scarica Psytify");

            // Paused: the activity is cleared, once; then nothing at all.
            presence.set(None);
            let (_, command) = frames.recv_timeout(WAIT).expect("clear");
            assert!(command["args"]["activity"].is_null());
            assert_eq!(command["nonce"], "2");
            assert!(frames.recv_timeout(Duration::from_millis(300)).is_err(), "no frames without a change");
            drop(presence);
            // Closing the link says goodbye.
            assert_eq!(frames.recv_timeout(WAIT).map(|(op, _)| op), Ok(OP_FRAME), "last clear");
            assert_eq!(frames.recv_timeout(WAIT).map(|(op, _)| op), Ok(OP_CLOSE));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn discord_that_starts_later_is_found_with_a_backoff() {
            let dir = dir("late");
            let (presence, statuses) = start(&dir);
            presence.set(Some(playing(None)));
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::NotRunning));
            let frames = serve(&dir, Script { reject: false, hang_up_first: None });
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::Connected(Some("marea".into()))));
            // What was wanted while Discord was away arrives on connection.
            assert_eq!(frames.recv_timeout(WAIT).map(|(op, _)| op), Ok(OP_HANDSHAKE));
            let (_, command) = frames.recv_timeout(WAIT).expect("activity");
            assert_eq!(command["args"]["activity"]["details"], "Low Tide");
            // The not-running status was reported once, not at every retry.
            assert!(statuses.try_recv().is_err());
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_restarted_discord_gets_the_activity_again() {
            let dir = dir("restart");
            let frames = serve(&dir, Script { reject: false, hang_up_first: Some(1) });
            let (presence, statuses) = start(&dir);
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::Connected(Some("marea".into()))));
            presence.set(Some(playing(None)));
            // Hung up on the first command, unanswered: reported, then reconnected and resent.
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::NotRunning));
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::Connected(Some("marea".into()))));
            let ops: Vec<u32> = std::iter::from_fn(|| frames.recv_timeout(Duration::from_millis(500)).ok())
                .map(|(op, _)| op)
                .collect();
            assert_eq!(ops, [OP_HANDSHAKE, OP_FRAME, OP_HANDSHAKE, OP_FRAME]);
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn an_unknown_application_id_is_reported_as_rejected() {
            let dir = dir("rejected");
            let _frames = serve(&dir, Script { reject: true, hang_up_first: None });
            let (_presence, statuses) = start(&dir);
            assert_eq!(statuses.recv_timeout(WAIT), Ok(DiscordStatus::Rejected));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
