//! Playback (step 4.3): queue, tracks prepared in advance, clock, sleep timer,
//! automatic playback, counted plays and the core's tick.
//!
//! The domain owns the queue, the volume, the quality, the equalizer and the autoplay of `config.json`
//! (it hands them to the settings, as the library does) and the audio output: the host holds it, on the
//! core's thread, and runs the [`AudioOp`]s that the reducer asks for; what the audio says
//! (started or not, the position, the track ended) comes back as [`AudioFact`] in the same round.
//!
//! **The position is not published.** The view carries a [`Clock`], anchored at each transition and
//! when the tick senses a drift beyond `clock::DRIFT` (250 ms): each frontend computes `clock.at(now)`. The
//! tick (`Timer::Tick`, 250 ms) is armed only while playing; paused, stopped or loading, the
//! core does not wake up. A tick that changes nothing publishes nothing.
//!
//! With step 4.3b the domain also owns the track's text (loaded only if a frontend shows it,
//! [`PlaybackCmd::Lyrics`]), the radio, the albums and mixes to play, and what the system and Discord
//! show of the track (`system.rs`): the media-key commands enter as
//! `Input::Media` and become commands of the domain.
//!
//! The outcomes the frontend must show (the timer that stops the music, the autoplay that adds tracks,
//! a failed seek, a track the server no longer has) have no channel: they sit in the view as [`Raised`],
//! the last one with its sequence number, and the frontend reacts to the new number.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::api::client::is_rate_limited;
use crate::api::{self, Album, ApiClient, ArtistPage, Quality, Track};
use crate::config::{self, PlaybackFields, taste};
use crate::deep_link::{DeepLinkSeek, now_epoch_ms, resolve_deep_seek};
use crate::effect::{self, Effect, TimerKey};
use crate::error::AppError;
use crate::feed::Feed;
use crate::media;
use crate::offline::{self, LocalFile, LostReason, SavedTrack};
use crate::player::lyrics::Text;
use crate::player::stream::StreamBuffer;
use crate::player::{Advance, AudioOutput, Clock, PlaybackState, Queue, Repeat, WarmCache, eq, seek, solco};
use crate::shared::Shared;
use crate::state::library::LibraryCmd;
use crate::state::system::{Artwork, System};

/// How often the core ticks while a track plays.
pub const TICK: Duration = Duration::from_millis(250);
/// Below this position "previous" changes track, above it restarts from the beginning.
const RESTART_THRESHOLD: Duration = Duration::from_secs(3);
/// How long before the end the whole next track starts downloading (its head is already
/// warm since the current one started): the change is immediate.
const PREFETCH_BEFORE_END: Duration = Duration::from_secs(25);
/// Queue tracks prepared in advance while one plays.
const WARM_AHEAD: usize = 2;
/// Tracks added by automatic playback each time.
const AUTOPLAY_COUNT: usize = 10;
/// Automatic playback tops the queue up when this many tracks or fewer are left after the current one.
const AUTOPLAY_TOP_UP: usize = 2;
/// Tracks started recently that automatic playback does not offer again.
const RECENT_TRACKS: usize = 50;
/// Tracks of a radio.
const RADIO_SIZE: usize = 25;
/// After how long a track counts as listened to.
const HEARD_AFTER: Duration = Duration::from_secs(30);
/// Between two ticks the position advances by more than this only through a jump (seek): it is not listening.
const LISTENED_STEP: Duration = Duration::from_secs(1);
/// Listening time reaches the library in groups of at least this many milliseconds, and at each
/// pause, end or track change: a publish every few seconds would wake the frontends
/// for nothing.
const LISTENED_FLUSH_MS: u64 = 15_000;
/// Minimum backoff when `stream-url` returns `429` (`5s -> 10s`), capped at `STREAM_RATE_LIMIT_MAX`.
pub const STREAM_RATE_LIMIT_MIN: Duration = Duration::from_secs(5);
pub const STREAM_RATE_LIMIT_MAX: Duration = Duration::from_secs(60);
/// Maximum automatic retries on `429` before surfacing the rate-limit error.
pub const MAX_LOAD_RATE_LIMIT_RETRIES: u32 = 2;
/// How long to wait before each new attempt at a track that did not open for a passing reason (no answer, a
/// timeout, a `5xx`): after the last one the next step of the recovery is tried.
pub const LOAD_RETRY_WAITS: [Duration; 2] = [Duration::from_millis(800), Duration::from_millis(2_500)];
/// Tracks in a row that may be skipped because they cannot play: past that the problem is not the track, and
/// the player stops and says so instead of running through the whole queue.
pub const MAX_SKIPS_IN_A_ROW: u32 = 4;
/// A track that ends this long before its end with its download broken was cut off, not finished.
const CUT_OFF_MARGIN: Duration = Duration::from_secs(6);
/// How many times a track cut off by the network is picked up again where it was.
const MAX_CUT_OFFS: u32 = 3;
/// Cooldown applied to `Warm` / `warm_ahead` / `prefetch_next` after a `429`.
pub const WARM_RATE_LIMIT_COOLDOWN: Duration = Duration::from_secs(20);

/// Backoff after a `429` on `stream-url`, respecting a server `Retry-After` hint if larger.
pub fn stream_rate_limit_wait(attempt: u32, retry_after: Option<Duration>) -> Duration {
    let shift = attempt.min(3);
    let backoff =
        Duration::from_secs((STREAM_RATE_LIMIT_MIN.as_secs() << shift).min(STREAM_RATE_LIMIT_MAX.as_secs()));
    retry_after.map_or(backoff, |hint| backoff.max(hint).min(Duration::from_secs(120)))
}

/// After how long the timer stops the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepChoice {
    Minutes(u32),
    /// At the end of the track playing.
    EndOfTrack,
}

impl SleepChoice {
    /// The menu's choices, in order.
    pub const ALL: [Self; 6] = [
        Self::Minutes(5),
        Self::Minutes(15),
        Self::Minutes(30),
        Self::Minutes(45),
        Self::Minutes(60),
        Self::EndOfTrack,
    ];

    pub fn label(self) -> String {
        match self {
            Self::Minutes(60) => "1 ora".into(),
            Self::Minutes(n) => format!("{n} minuti"),
            Self::EndOfTrack => "Alla fine del brano".into(),
        }
    }
}

/// The active timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimer {
    pub choice: SleepChoice,
    pub until: Option<Instant>,
}

impl SleepTimer {
    pub fn new(choice: SleepChoice, now: Instant) -> Self {
        let until = match choice {
            SleepChoice::Minutes(n) => Some(now + Duration::from_secs(u64::from(n) * 60)),
            SleepChoice::EndOfTrack => None,
        };
        Self { choice, until }
    }

    /// The time left, in short text ("12 min", "fine brano").
    pub fn remaining_label(&self, now: Instant) -> String {
        match self.until {
            Some(until) => {
                let secs = until.saturating_duration_since(now).as_secs();
                if secs >= 60 { format!("{} min", secs.div_ceil(60)) } else { format!("{secs} s") }
            }
            None => "fine brano".into(),
        }
    }

    pub fn expired(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| until <= now)
    }
}

/// After how long a track counts as listened to: 30 seconds, or half if it lasts less than a minute.
pub fn heard_enough(position: Duration, length: Duration) -> bool {
    position >= HEARD_AFTER.min(length / 2)
}

/// The group to follow (jam): the queue, the track, the shared position and whether the group plays.
#[derive(Debug, Clone)]
pub struct Align {
    /// The tracks in the group's order, if the local queue must be made again (shuffle turns off: the order
    /// is decided by whoever plays first). `None` if it is already that one.
    pub tracks: Option<Vec<Track>>,
    /// The position of the current track in the listening order.
    pub index: usize,
    pub position: Duration,
    pub playing: bool,
}

/// The domain's commands.
#[derive(Debug, Clone)]
pub enum PlaybackCmd {
    /// Replaces the queue with `tracks` and starts the one at `start`.
    Play {
        tracks: Arc<[Track]>,
        start: usize,
    },
    /// Replaces the queue with this one track and starts it at the point of a shared link (Listen Along): the
    /// position is worked out when the audio is open, so the time the track took to load is not lost. It
    /// is the same for every frontend; a seek sent right after a `Play` would be ignored while loading.
    PlayFrom {
        track: Box<Track>,
        seek: DeepLinkSeek,
    },
    /// Like [`PlaybackCmd::Play`], but the track waits at 0:00 in silence (state `Paused`, nothing of it heard
    /// or read) until [`PlaybackCmd::Release`], any other start, a stop or a toggle. The DJ uses it to keep
    /// the song out from under its voice.
    PlayHeld {
        tracks: Arc<[Track]>,
        start: usize,
    },
    /// Lets the held track go: it fades in at once. Without a held track it does nothing.
    Release,
    /// Stops, instead of going on, when this track ends (`None` cancels it). Any new load cancels it too.
    /// The DJ uses it to put its next set in place of the next track.
    StopAfter(Option<Uuid>),
    /// Replaces the queue, turns shuffle on and starts from a random track.
    ShufflePlay(Arc<[Track]>),
    /// Jumps to the queue entry at that position of the listening order and starts it.
    PlayAt(usize),
    /// Play and pause; from stopped or after an error, it restarts the current track.
    Toggle,
    /// Idempotent pause (also pauses a track still loading once ready).
    Pause,
    /// Idempotent play/resume (from paused, stopped, or error).
    Resume,
    /// Handed-off queue from LAN Connect at exact index, position, and playing state.
    TransferIn {
        tracks: Vec<Track>,
        index: usize,
        position: Duration,
        playing: bool,
    },
    Next,
    Previous,
    SeekTo(Duration),
    /// Forward (positive) or back, in seconds.
    SeekBy(i64),
    /// A fraction of the track's duration (0 – 1).
    SeekFraction(f32),
    /// The volume (0 – 1). It does not save by itself: it is saved with [`PlaybackCmd::Save`] (on release of the
    /// slider) or with the next change that saves.
    Volume(f32),
    ToggleMute,
    Quality(Quality),
    EqualizerEnabled(bool),
    EqualizerAuto(bool),
    EqualizerBand {
        band: usize,
        gain: f32,
    },
    EqualizerGains([f32; eq::BANDS]),
    Sleep(Option<SleepChoice>),
    Autoplay(bool),
    /// The feedback sound of a press, mixed over whatever is playing.
    Click,
    /// Prepares the head of a track that may be listened to (the mouse has stopped on it).
    Warm(Uuid),
    Enqueue(Box<Track>),
    EnqueueNext(Box<Track>),
    /// Removes the entry at that position of the listening order.
    Remove(usize),
    Clear,
    /// Drag reorder: from one position of the listening order to another.
    Move {
        from: usize,
        to: usize,
    },
    ToggleShuffle,
    CycleRepeat,
    /// `new` in place of the track `old` in the queue (found again in the catalog, or reread from the server). If
    /// `restart` and the current track has changed, it restarts.
    ReplaceTrack {
        old: Uuid,
        new: Box<Track>,
        restart: bool,
    },
    /// The track `old` was not found again in the catalog: if it is the current one, it stays in error.
    HealFailed(Uuid),
    /// The covers the catalog has just sent back, per track.
    PatchCovers(Arc<HashMap<Uuid, Option<String>>>),
    /// We are inside a jam: the queue belongs to the group, the autoplay adds nothing by itself.
    Group(bool),
    /// Aligns playback to the group.
    Align(Box<Align>),
    /// Hands the volume and the equalizer to the settings as they are (release of the slider).
    Save,
    /// A frontend shows (or stops showing) the track's text: the core loads it only while it is
    /// needed. Sending it again with `true` retries a text that did not arrive.
    Lyrics(bool),
    /// Plays an album from the beginning: its tracks are not in the feed in full, the core asks for them
    /// of the server.
    PlayAlbum(Uuid),
    /// Starts a radio from a track: it, then others of the same artist and a few tracks to discover.
    StartRadio(Box<Track>),
    /// Plays the mix at that position of the Home's feed.
    PlayMix(usize),
    /// The current track's cover already decoded, for Android's media session.
    Artwork(Box<Artwork>),
}

/// Something the frontend must make known to the listener.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackEvent {
    /// The sleep timer has stopped the music.
    SleepStopped,
    /// Automatic playback has added tracks to the queue.
    AutoplayAdded,
    /// Moving within the track did not succeed.
    SeekFailed,
    /// A radio has started from this track.
    RadioStarted(Arc<Track>),
    /// An album has started: its covers can be prepared.
    AlbumStarted,
    /// The album asked for did not arrive.
    PlayFailed(AppError),
    /// This track cannot play in any way and the queue has gone on to the next one.
    Skipped(Arc<Track>),
    /// The system asked to bring the window to the front (the desktop widget).
    Raise,
}

/// The track's text that a frontend shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum LyricsState {
    #[default]
    Idle,
    Loading,
    Ready(Arc<Text>),
    Failed(AppError),
}

/// The text of `track` and where it has got to: the frontend shows it if `track` is the current track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LyricsView {
    pub track: Option<Uuid>,
    pub state: LyricsState,
}

/// The latest [`PlaybackEvent`], with a sequence number that grows with each event: the frontend
/// shows it when the number is new.
#[derive(Debug, Clone, PartialEq)]
pub struct Raised {
    pub seq: u64,
    pub event: PlaybackEvent,
}

/// What the frontends see of the domain.
#[derive(Debug, Clone, Default)]
pub struct PlaybackView {
    pub state: PlaybackState,
    /// Where the track is and whether it runs. The position now is `clock.at(Instant::now())`.
    pub clock: Clock,
    /// Grows at each load: each track that starts has its number.
    pub generation: u64,
    /// The number of the load that started last (0 if none): it changes when a track
    /// really starts playing.
    pub started: u64,
    /// Grows at each move within the track (seek, restart from the beginning, alignment to the group): whoever
    /// keeps a second clock (the music video, the system's controls) realigns when it changes.
    pub seeks: u64,
    /// The volume (0 – 1); 0 while muted.
    pub volume: f32,
    pub muted: bool,
    pub quality: Quality,
    pub equalizer: eq::Settings,
    /// Live curve currently applied by Automatic EQ ("Automatico"), `None` when disabled or manual.
    pub auto_eq_gains: Option<[f32; eq::BANDS]>,
    pub autoplay: bool,
    pub sleep: Option<SleepTimer>,
    pub queue: Arc<Queue>,
    /// The current track has already been counted in the plays.
    pub play_counted: bool,
    pub event: Option<Raised>,
    /// The track's text, loaded only while a frontend asks for it ([`PlaybackCmd::Lyrics`]).
    pub lyrics: LyricsView,
    /// Why the audio output did not open at startup.
    pub device_error: Option<AppError>,
}

impl PlaybackView {
    pub fn is_playing(&self) -> bool {
        self.state.is_playing()
    }

    /// There is a track playing or paused.
    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }

    /// The track's position at `now`.
    pub fn position(&self, now: Instant) -> Duration {
        self.clock.at(now)
    }
}

/// The domain's timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Timer {
    /// The tick: reads the audio's position and state. Armed only while playing.
    Tick,
    /// Retries a rate-limited `stream-url` load after backoff.
    RetryLoad,
}

/// The domain's async jobs (network), which the host runs on the runtime.
#[derive(Debug)]
pub(crate) enum Job {
    /// Opens the track for progressive listening (with the renewal of the expired URL, `api::with_fresh_url`).
    /// With `local`, the file downloaded to the device takes precedence: if it does not open (it is missing, or
    /// weighs differently) it falls back to the network, and the outcome says so in `lost`.
    Load {
        api: Result<ApiClient, AppError>,
        track_id: Uuid,
        quality: Quality,
        generation: u64,
        local: Option<LocalFile>,
    },
    /// Prepares a track: only the head, or the whole (the next of the queue, at the end of the track).
    Warm { api: Result<ApiClient, AppError>, track_id: Uuid, quality: Quality, whole: bool },
    /// Other tracks of the artist, for the end of the queue. `ticket` says which queue the reply belongs to.
    Autoplay { api: Result<ApiClient, AppError>, artist: Uuid, ticket: u64 },
    /// A track's text.
    Lyrics { api: Result<ApiClient, AppError>, track_id: Uuid },
    /// The tracks of an album to play. `ticket` says which request the reply belongs to.
    Album { api: Result<ApiClient, AppError>, id: Uuid, ticket: u64 },
    /// The artist of a radio: their tracks are the "same voice" part of the queue.
    Radio { api: Result<ApiClient, AppError>, start: Box<Track>, ticket: u64 },
}

/// The outcome of a [`Job`], which goes back to the domain.
#[derive(Debug)]
pub(crate) enum Done {
    /// `lost`: the downloaded file that had to be played was no longer the one in the index.
    Loaded {
        generation: u64,
        result: Result<StreamBuffer, AppError>,
        lost: Option<LostReason>,
    },
    Warmed {
        track_id: Uuid,
        quality: Quality,
        result: Result<StreamBuffer, AppError>,
    },
    Autoplay {
        ticket: u64,
        result: Result<Box<ArtistPage>, AppError>,
    },
    Lyrics {
        track_id: Uuid,
        result: Result<Arc<Text>, AppError>,
    },
    Album {
        ticket: u64,
        result: Result<Box<Album>, AppError>,
    },
    Radio {
        ticket: u64,
        start: Box<Track>,
        result: Result<Box<ArtistPage>, AppError>,
    },
}

/// An operation on the audio output, which the host runs on the core's thread.
#[derive(Debug)]
pub(crate) enum AudioOp {
    Play {
        stream: StreamBuffer,
        volume: f32,
        /// Open the track silent and still at 0:00 until `Resume` (the DJ is speaking).
        hold: bool,
        track_id: Uuid,
        cached_auto_eq: Option<[f32; eq::BANDS]>,
    },
    Pause,
    Resume,
    Stop,
    Seek(Duration),
    Volume(f32),
    Equalizer(eq::Settings),
    AutoEqCurve {
        track_id: Uuid,
        gains: [f32; eq::BANDS],
    },
    /// Reads the position, whether the track has ended and whether a seek has failed.
    Poll,
    /// Plays DJ voice bytes on the secondary mixer channel (the DJ keeps the music held meanwhile).
    PlayVoice(Vec<u8>),
    /// Plays the press sound.
    Click,
    /// Stops DJ voice playback.
    StopVoice,
    /// Polls whether the DJ voice channel is still playing.
    PollVoice,
}

/// What the audio output answers.
#[derive(Debug)]
pub(crate) enum AudioFact {
    /// The track has started, or the output did not open it.
    Started(Result<(), AppError>),
    /// The true position after a pause.
    Position(Duration),
    Polled {
        position: Duration,
        finished: bool,
        seek_failed: bool,
        measured_auto_eq: Option<(Uuid, [f32; eq::BANDS])>,
    },
    VoiceStarted(Result<(), AppError>),
    VoicePlaying(bool),
}

/// Runs `op` on the output `audio` (absent if there is no sound card). It is here because the
/// host and the synchronous test core both use it.
pub(crate) fn run_audio(audio: &mut Option<AudioOutput>, op: AudioOp) -> Option<AudioFact> {
    match (op, audio.as_mut()) {
        (AudioOp::Play { stream, volume, hold, track_id, cached_auto_eq }, Some(audio)) => {
            let result = audio.play_track(track_id, &stream, volume, hold, cached_auto_eq);
            Some(AudioFact::Started(result))
        }
        (AudioOp::Play { .. }, None) => Some(AudioFact::Started(Err(AppError::AudioDevice))),
        (AudioOp::Pause, Some(audio)) => {
            audio.pause();
            Some(AudioFact::Position(audio.position()))
        }
        (AudioOp::Resume, Some(audio)) => {
            audio.resume();
            None
        }
        (AudioOp::Stop, Some(audio)) => {
            audio.stop();
            None
        }
        (AudioOp::Seek(to), Some(audio)) => {
            audio.seek(to);
            None
        }
        (AudioOp::Volume(volume), Some(audio)) => {
            audio.set_volume(volume);
            None
        }
        (AudioOp::Equalizer(settings), Some(audio)) => {
            audio.set_equalizer(settings);
            None
        }
        (AudioOp::AutoEqCurve { track_id, gains }, Some(audio)) => {
            audio.set_auto_eq_curve(track_id, gains);
            None
        }
        (AudioOp::Poll, Some(audio)) => Some(AudioFact::Polled {
            position: audio.position(),
            finished: audio.finished(),
            seek_failed: audio.take_seek_failure(),
            measured_auto_eq: audio.take_measured_auto_eq(),
        }),
        (AudioOp::Click, Some(audio)) => {
            audio.play_click();
            None
        }
        (AudioOp::PlayVoice(bytes), Some(audio)) => Some(AudioFact::VoiceStarted(audio.play_voice(bytes))),
        (AudioOp::PlayVoice(_), None) => Some(AudioFact::VoiceStarted(Err(AppError::AudioDevice))),
        (AudioOp::StopVoice, Some(audio)) => {
            audio.stop_voice();
            None
        }
        (AudioOp::PollVoice, Some(audio)) => Some(AudioFact::VoicePlaying(audio.is_voice_playing())),
        (AudioOp::PollVoice, None) => Some(AudioFact::VoicePlaying(false)),
        (_, None) => None,
    }
}

/// The group's track to reach when its audio starts.
#[derive(Debug, Clone, Copy)]
struct Target {
    track: Uuid,
    position: Duration,
    playing: bool,
    /// A shared link's point: counted again when the audio opens (the load took time).
    seek: Option<DeepLinkSeek>,
}

/// A request for automatic playback that is on its way.
#[derive(Debug, Clone, Copy)]
struct AutoplayAsk {
    /// The queue it was asked for: a later `Play` supersedes it.
    ticket: u64,
    /// The track has already ended and the music waits for the answer.
    waiting: bool,
}

/// The domain's state: the published view and what stays inside the core.
#[derive(Debug)]
pub(crate) struct Playback {
    pub(crate) view: Arc<PlaybackView>,
    api: Result<ApiClient, AppError>,
    /// The chosen backend that gave `api`: if it changes in the settings, `api` is made again.
    server: Option<String>,
    /// The catalog's recent tracks (from which the Home's feed comes): the store of spare tracks for the
    /// automatic playback.
    pool: Option<Arc<[Track]>>,
    warm: WarmCache,
    /// The last track played, with its quality: it is listened to again from the buffer, without downloading it again.
    cached: Option<(Uuid, Quality, StreamBuffer)>,
    /// The track starting on the audio output.
    starting: Option<(Uuid, Quality, StreamBuffer)>,
    /// The downloaded files to play from, from the downloads domain: a track that has its file
    /// plays from there, without network.
    local: Arc<HashMap<Uuid, LocalFile>>,
    /// The downloaded files that could not be played, to tell the downloads (`take_lost_files`).
    lost_files: Vec<(Uuid, LostReason)>,
    /// The volume from before the mute.
    before_mute: Option<f32>,
    /// The request for automatic playback in flight, if any.
    autoplay_ask: Option<AutoplayAsk>,
    /// The (ticket, last track) automatic playback was already asked for: a failed or empty answer is not asked
    /// again until the queue or its last track changes (the tick would otherwise repeat it).
    autoplay_tried: Option<(u64, Uuid)>,
    /// The last automatic playback request did not reach the server: only then do the device's tracks stand in.
    autoplay_offline: bool,
    /// More songs of the list one is listening to are on their way: automatic playback adds none of its own yet.
    more_coming: bool,
    /// The tracks started lately, newest last (bounded): automatic playback does not offer them again.
    recent: VecDeque<Uuid>,
    /// The tracks on the device: automatic playback falls back to them with no network.
    saved: Shared<SavedTrack>,
    group: bool,
    healing: HashSet<Uuid>,
    /// The tracks the server no longer has, for the catalog to find again (`take_heal`): it answers
    /// with `ReplaceTrack` or `HealFailed`.
    heal: Vec<Arc<Track>>,
    /// The tracks just counted as listened to, to tell the social domain (`take_listens`): its
    /// profile sends them to the server, if there is a sign-in at that moment.
    listens: Vec<Uuid>,
    target: Option<Target>,
    /// The next load starts held (set by `PlayHeld`, consumed by `begin_loading`).
    hold_next: bool,
    /// The track loaded or loading waits silent at 0:00 until released.
    held: bool,
    /// The track after which the music stops instead of advancing.
    stop_after: Option<Uuid>,
    /// Where to resume the current entry after a restart (read from `config.json`, or kept at
    /// shutdown). Only «play» on the stopped entry uses it; starting anything else forgets it.
    resume: Option<(Uuid, Duration)>,
    /// The audio's position at the previous tick: the listening time is the difference.
    last_polled: Duration,
    /// Milliseconds listened to that the library does not have yet.
    listened_ms: u64,
    ticking: bool,
    /// A `config.json` field has changed and the settings have not taken it yet (`take_persist`).
    persist: bool,
    seed: u64,
    events: u64,
    /// The system time at startup, in seconds since 1970, and the first instant seen: the time of a
    /// counted listen is derived from here, because the reducer does not read the clock.
    unix: u64,
    origin: Option<Instant>,
    /// What the domain asks of the library (plays, replaced tracks): `CoreState` sorts it out.
    library: Vec<LibraryCmd>,
    /// A frontend shows the text.
    lyrics_wanted: bool,
    /// The number of the last request of an album or a radio: the reply of a superseded request
    /// (another choice in the meantime) is ignored.
    ticket: u64,
    /// The Home's feed, from which the mixes come.
    feed: Option<Arc<Feed>>,
    /// Tracks excluded from the taste profile (radio/autoplay skip them, plays aren't sent to taste).
    excluded_taste: HashSet<Uuid>,
    /// Bounded per-track Automatic EQ curve cache.
    auto_eq_cache: eq::AutoEqCache,
    /// What the system and Discord show.
    system: System,
    load_rate_limit_retries: u32,
    /// Attempts already made at the current track after a passing failure ([`LOAD_RETRY_WAITS`]).
    load_retries: u32,
    /// The current track is asked for in this quality instead of the chosen one, which did not play.
    other_quality: Option<Quality>,
    /// Tracks skipped since the last one that played.
    skipped: u32,
    /// The track last cut off by the network and how many times it was picked up again.
    cut_off: Option<(Uuid, u32)>,
    retry_load_armed: bool,
    warm_cooldown_until: Option<Instant>,
    last_now: Option<Instant>,
}

impl Default for Playback {
    fn default() -> Self {
        let fields = config::CoreConfig::default().playback();
        Self::new(fields, None, 0, 0)
    }
}

/// The next step of a SplitMix64 generator: from one seed another comes out, with no clock.
fn next_seed(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Playback {
    /// The domain with the fields read at startup. `seed` and `unix` (seconds since 1970) are chosen by the host.
    pub(crate) fn new(mut fields: PlaybackFields, server: Option<String>, seed: u64, unix: u64) -> Self {
        // Repeat is a choice of the session, not of the disk: a repeat mode left on by an earlier run would
        // silently loop whatever is played next and hide automatic playback.
        if fields.queue.repeat() != Repeat::Off {
            Arc::make_mut(&mut fields.queue).set_repeat(Repeat::Off);
        }
        let resume = fields
            .queue
            .current()
            .filter(|_| fields.position_ms > 0)
            .map(|track| (track.id, Duration::from_millis(fields.position_ms)));
        let auto_eq_gains =
            (fields.equalizer.enabled && fields.equalizer.auto_eq).then_some([0.0; eq::BANDS]);
        let view = PlaybackView {
            volume: fields.volume.clamp(0.0, 1.0),
            quality: fields.quality,
            equalizer: fields.equalizer,
            auto_eq_gains,
            autoplay: fields.autoplay,
            queue: fields.queue,
            // The stopped entry shows where it will resume.
            clock: Clock { position: resume.map_or(Duration::ZERO, |(_, at)| at), ..Clock::default() },
            ..PlaybackView::default()
        };
        Self {
            view: Arc::new(view),
            api: ApiClient::new(&config::api_url(server.as_deref())),
            server,
            pool: None,
            warm: WarmCache::default(),
            cached: None,
            starting: None,
            local: Arc::default(),
            lost_files: Vec::new(),
            before_mute: None,
            autoplay_ask: None,
            autoplay_tried: None,
            autoplay_offline: false,
            more_coming: false,
            recent: VecDeque::new(),
            saved: Shared::default(),
            group: false,
            healing: HashSet::new(),
            heal: Vec::new(),
            listens: Vec::new(),
            target: None,
            hold_next: false,
            held: false,
            stop_after: None,
            resume,
            last_polled: Duration::ZERO,
            listened_ms: 0,
            ticking: false,
            persist: false,
            seed,
            events: 0,
            unix,
            origin: None,
            library: Vec::new(),
            lyrics_wanted: false,
            ticket: 0,
            feed: None,
            excluded_taste: HashSet::new(),
            auto_eq_cache: eq::AutoEqCache::default(),
            system: System::default(),
            load_rate_limit_retries: 0,
            load_retries: 0,
            other_quality: None,
            skipped: 0,
            cut_off: None,
            retry_load_armed: false,
            warm_cooldown_until: None,
            last_now: None,
        }
    }

    /// The audio output did not open: the view says so, and the first track receives this error.
    pub(crate) fn set_device_error(&mut self, error: Option<AppError>) {
        if self.view.device_error != error {
            Arc::make_mut(&mut self.view).device_error = error;
        }
    }

    /// The backend chosen in the settings has changed: the HTTP client is made again.
    pub(crate) fn set_server(&mut self, server: &Option<String>) {
        if self.server != *server {
            self.server.clone_from(server);
            self.api = ApiClient::new(&config::api_url(server.as_deref()));
            self.warm_cooldown_until = None;
        }
    }

    fn take_retry_after(&self) -> Option<Duration> {
        self.api.as_ref().ok().and_then(ApiClient::take_retry_after)
    }

    fn record_warm_cooldown(&mut self, retry_after: Option<Duration>) {
        let wait = retry_after.unwrap_or(WARM_RATE_LIMIT_COOLDOWN).max(WARM_RATE_LIMIT_COOLDOWN);
        if let Some(now) = self.last_now {
            self.warm_cooldown_until = Some(now + wait);
        }
    }

    fn warm_in_cooldown(&mut self) -> bool {
        match (self.warm_cooldown_until, self.last_now) {
            (Some(until), Some(now)) if now < until => true,
            (Some(_), Some(_)) => {
                self.warm_cooldown_until = None;
                false
            }
            _ => false,
        }
    }

    pub(crate) fn set_pool(&mut self, pool: Option<&Arc<[Track]>>) {
        let same = match (&self.pool, pool) {
            (Some(held), Some(new)) => Arc::ptr_eq(held, new),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.pool = pool.cloned();
        }
    }

    pub(crate) fn set_excluded_taste(&mut self, excluded: HashSet<Uuid>) {
        if self.excluded_taste != excluded {
            self.excluded_taste = excluded;
        }
    }

    /// The `config.json` fields of this domain as they are now: the volume is the one from before
    /// the mute.
    pub(crate) fn fields(&self, now: Instant) -> PlaybackFields {
        PlaybackFields {
            volume: self.before_mute.unwrap_or(self.view.volume),
            queue: Arc::clone(&self.view.queue),
            position_ms: u64::try_from(self.resume_point(now).as_millis()).unwrap_or(u64::MAX),
            quality: self.view.quality,
            equalizer: self.view.equalizer,
            autoplay: self.view.autoplay,
        }
    }

    /// Where the current entry would resume: the clock while it plays or is paused, the target
    /// while it loads to resume, the saved point while it is stopped, otherwise its start.
    fn resume_point(&self, now: Instant) -> Duration {
        let current = self.view.queue.current().map(|track| track.id);
        let at = |(track, position): (Uuid, Duration)| (Some(track) == current).then_some(position);
        match self.view.state {
            PlaybackState::Playing | PlaybackState::Paused => self.view.clock.at(now),
            PlaybackState::Loading { .. } => {
                self.target.as_ref().and_then(|t| at((t.track, t.position))).unwrap_or_default()
            }
            PlaybackState::Stopped | PlaybackState::Error(_) => self.resume.and_then(at).unwrap_or_default(),
        }
    }

    /// Playback is in a group (a jam): for the jam's tests.
    #[cfg(test)]
    pub(crate) fn grouped(&self) -> bool {
        self.group
    }

    /// Says whether there is something to hand to the settings, and resets it.
    pub(crate) fn take_persist(&mut self) -> bool {
        std::mem::take(&mut self.persist)
    }

    /// What the domain asks of the library, and empties it.
    pub(crate) fn take_library(&mut self) -> Vec<LibraryCmd> {
        std::mem::take(&mut self.library)
    }

    /// The downloaded files to play from, from the downloads domain.
    pub(crate) fn set_local(&mut self, local: &Arc<HashMap<Uuid, LocalFile>>) {
        if !Arc::ptr_eq(&self.local, local) {
            self.local = Arc::clone(local);
        }
    }

    /// The index of the tracks on the device, from the downloads domain (no network: automatic playback uses them).
    pub(crate) fn set_saved(&mut self, saved: &Shared<SavedTrack>) {
        if !self.saved.same(saved) {
            self.saved = saved.clone();
        }
    }

    /// The downloaded files that could not be played, and empties them: the downloads mark them lost.
    pub(crate) fn take_lost_files(&mut self) -> Vec<(Uuid, LostReason)> {
        std::mem::take(&mut self.lost_files)
    }

    /// The tracks just counted as listened to, and empties them: the profile sends them to the server.
    pub(crate) fn take_listens(&mut self) -> Vec<Uuid> {
        std::mem::take(&mut self.listens)
    }

    /// The tracks the server no longer has, and empties them: the catalog finds them again.
    pub(crate) fn take_heal(&mut self) -> Vec<Arc<Track>> {
        std::mem::take(&mut self.heal)
    }

    /// The Home's feed has changed: the mixes come from there.
    pub(crate) fn set_feed(&mut self, feed: &Arc<Feed>) {
        if !self.feed.as_ref().is_some_and(|held| Arc::ptr_eq(held, feed)) {
            self.feed = Some(Arc::clone(feed));
        }
    }

    /// The Discord setting (switch and app) read from the settings: if it changes it turns the link on or
    /// off.
    pub(crate) fn set_discord(
        &mut self,
        presence: bool,
        app_id: &str,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if self.system.set_discord(presence, app_id, effects) {
            self.system.sync(&self.view, now, effects);
        }
    }

    /// Updates the share URL, active Jam, and DJ state used for Discord Rich Presence metadata.
    pub(crate) fn set_discord_context(
        &mut self,
        share_base_url: &str,
        jam_code: Option<&str>,
        jam_members: usize,
        dj_active: bool,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if self.system.set_discord_context(share_base_url, jam_code, jam_members, dj_active) {
            self.system.sync(&self.view, now, effects);
        }
    }

    /// The system's media link is ready: it is told what plays.
    pub(crate) fn media_ready(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        self.system.ready();
        self.sync(now, effects);
    }

    /// A command arrived from the system (media keys, desktop widget, headphones): it becomes the
    /// command the listener would give from the interface.
    pub(crate) fn media(&mut self, event: media::Event, now: Instant, effects: &mut Vec<Effect>) {
        use media::Event;
        let playing = self.view.is_playing();
        let command = match event {
            Event::Ready(_) => return self.media_ready(now, effects),
            Event::Play if !playing => PlaybackCmd::Toggle,
            Event::Pause if playing => PlaybackCmd::Toggle,
            Event::Play | Event::Pause => return,
            Event::Toggle => PlaybackCmd::Toggle,
            Event::Next => PlaybackCmd::Next,
            Event::Previous => PlaybackCmd::Previous,
            Event::SeekBy(secs) => PlaybackCmd::SeekBy(secs),
            Event::SetPosition(at) => PlaybackCmd::SeekTo(at),
            Event::SetVolume(volume) => {
                self.apply(PlaybackCmd::Volume(volume), now, effects);
                PlaybackCmd::Save
            }
            Event::Raise => {
                self.raise(PlaybackEvent::Raise);
                return self.sync(now, effects);
            }
        };
        self.apply(command, now, effects);
    }

    pub(crate) fn apply(&mut self, command: PlaybackCmd, now: Instant, effects: &mut Vec<Effect>) {
        self.last_now = Some(now);
        self.origin.get_or_insert(now);
        match command {
            PlaybackCmd::Play { tracks, start } => {
                self.next_ticket();
                let seed = self.next_seed();
                // A lone track has nothing to repeat «all»: it plays on into automatic playback. Repeat one
                // stays, because it was asked for.
                if tracks.len() == 1 && self.view.queue.repeat() == Repeat::All {
                    self.queue_mut().set_repeat(Repeat::Off);
                }
                self.queue_mut().replace(tracks.to_vec(), start, seed);
                self.start_current(now, effects);
            }
            PlaybackCmd::PlayFrom { track, seek } => {
                self.next_ticket();
                let seed = self.next_seed();
                // A lone track has nothing to repeat «all»: as in `Play`.
                if self.view.queue.repeat() == Repeat::All {
                    self.queue_mut().set_repeat(Repeat::Off);
                }
                let id = track.id;
                let position = resolve_deep_seek(seek, now_epoch_ms(), track.duration_ms);
                self.queue_mut().replace(vec![*track], 0, seed);
                self.target = Some(Target { track: id, position, playing: true, seek: Some(seek) });
                self.start_current(now, effects);
            }
            PlaybackCmd::PlayHeld { tracks, start } => {
                self.next_ticket();
                let seed = self.next_seed();
                if tracks.len() == 1 && self.view.queue.repeat() == Repeat::All {
                    self.queue_mut().set_repeat(Repeat::Off);
                }
                self.queue_mut().replace(tracks.to_vec(), start, seed);
                self.hold_next = true;
                self.start_current(now, effects);
                // Nothing to start: no track is left waiting for a release.
                self.hold_next = false;
            }
            PlaybackCmd::Release => self.release(now, effects),
            PlaybackCmd::StopAfter(track) => self.stop_after = track,
            PlaybackCmd::ShufflePlay(tracks) => {
                if tracks.is_empty() {
                    return;
                }
                self.next_ticket();
                let seed = self.next_seed();
                let start = usize::try_from(seed % tracks.len() as u64).unwrap_or(0);
                let queue = self.queue_mut();
                queue.set_shuffle(true, seed);
                queue.replace(tracks.to_vec(), start, seed);
                self.start_current(now, effects);
            }
            PlaybackCmd::PlayAt(position) => {
                self.next_ticket();
                self.queue_mut().jump(position);
                self.start_current(now, effects);
            }
            PlaybackCmd::Toggle => self.toggle(now, effects),
            PlaybackCmd::Pause => match self.view.state {
                PlaybackState::Playing => self.pause(now, effects),
                PlaybackState::Loading { track_id } => match &mut self.target {
                    Some(target) if target.track == track_id => target.playing = false,
                    _ => {
                        self.target = Some(Target {
                            track: track_id,
                            position: Duration::ZERO,
                            playing: false,
                            seek: None,
                        })
                    }
                },
                PlaybackState::Paused | PlaybackState::Stopped | PlaybackState::Error(_) => {}
            },
            PlaybackCmd::Resume => match self.view.state {
                PlaybackState::Paused => self.resume(now, effects),
                PlaybackState::Stopped | PlaybackState::Error(_) => self.toggle(now, effects),
                PlaybackState::Loading { track_id } => {
                    if let Some(target) = &mut self.target
                        && target.track == track_id
                    {
                        target.playing = true;
                    }
                }
                PlaybackState::Playing => {}
            },
            PlaybackCmd::TransferIn { tracks, index, position, playing } => {
                self.transfer_in(tracks, index, position, playing, now, effects);
            }
            PlaybackCmd::Next => self.skip(now, effects),
            PlaybackCmd::Previous => {
                if self.view.is_active() && self.view.clock.at(now) > RESTART_THRESHOLD {
                    self.seek_to(Duration::ZERO, now, effects);
                } else if self.queue_mut().previous().is_some() {
                    self.start_current(now, effects);
                }
            }
            PlaybackCmd::SeekTo(at) => {
                if self.view.is_active() {
                    self.seek_to(at, now, effects);
                }
            }
            PlaybackCmd::SeekBy(delta) => {
                if self.view.is_active() {
                    let duration = self.view.queue.current().map(Track::duration);
                    let target = seek::seek_by(self.view.clock.at(now), delta, duration);
                    self.seek_to(target, now, effects);
                }
            }
            PlaybackCmd::SeekFraction(fraction) => {
                if self.view.is_active()
                    && let Some(duration) = self.view.queue.current().map(Track::duration)
                {
                    self.seek_to(seek::seek_fraction(fraction, duration), now, effects);
                }
            }
            PlaybackCmd::Volume(level) => {
                self.before_mute = None;
                self.set_volume(level, effects);
            }
            PlaybackCmd::ToggleMute => {
                match self.before_mute.take() {
                    Some(previous) => self.set_volume(previous, effects),
                    None => {
                        self.before_mute = Some(self.view.volume);
                        self.set_volume(0.0, effects);
                    }
                }
                self.persist = true;
            }
            PlaybackCmd::Quality(quality) => {
                if quality != self.view.quality {
                    self.view_mut().quality = quality;
                    self.persist = true;
                }
            }
            PlaybackCmd::EqualizerEnabled(enabled) => {
                let mut settings = self.view.equalizer;
                settings.enabled = enabled;
                self.set_equalizer(settings, effects);
                self.sync_auto_eq_view(effects);
                self.persist = true;
            }
            PlaybackCmd::EqualizerAuto(auto_eq) => {
                let mut settings = self.view.equalizer;
                settings.auto_eq = auto_eq;
                self.set_equalizer(settings, effects);
                self.sync_auto_eq_view(effects);
                self.persist = true;
            }
            // While Automatico is in charge the manual gains are not edited.
            PlaybackCmd::EqualizerBand { .. } | PlaybackCmd::EqualizerGains(_)
                if self.view.equalizer.enabled && self.view.equalizer.auto_eq => {}
            PlaybackCmd::EqualizerBand { band, gain } => {
                let mut settings = self.view.equalizer;
                if let Some(slot) = settings.gains.get_mut(band) {
                    *slot = gain;
                    self.set_equalizer(settings, effects);
                }
            }
            PlaybackCmd::EqualizerGains(gains) => {
                let mut settings = self.view.equalizer;
                settings.gains = gains;
                self.set_equalizer(settings, effects);
                self.persist = true;
            }
            PlaybackCmd::Sleep(choice) => {
                let timer = choice.map(|choice| SleepTimer::new(choice, now));
                if self.view.sleep != timer {
                    self.view_mut().sleep = timer;
                }
            }
            PlaybackCmd::Click => effects.push(Effect::Audio(AudioOp::Click)),
            PlaybackCmd::Autoplay(on) => {
                if self.view.autoplay != on {
                    self.view_mut().autoplay = on;
                    self.persist = true;
                }
            }
            PlaybackCmd::Warm(id) => self.warm_track(id, effects),
            PlaybackCmd::Enqueue(track) => self.queue_mut().add(*track),
            PlaybackCmd::EnqueueNext(track) => self.queue_mut().enqueue_next(*track),
            PlaybackCmd::Remove(position) => {
                if position >= self.view.queue.len() {
                    return;
                }
                let was_current = self.queue_mut().remove(position);
                if was_current && self.view.is_active() {
                    self.start_current(now, effects);
                } else if self.view.queue.is_empty() {
                    self.stop(now, effects);
                }
            }
            PlaybackCmd::Clear => {
                if !self.view.queue.is_empty() {
                    self.queue_mut().clear();
                }
                self.stop(now, effects);
            }
            PlaybackCmd::Move { from, to } => {
                let len = self.view.queue.len();
                if from < len && to < len && from != to {
                    self.queue_mut().move_entry(from, to);
                }
            }
            PlaybackCmd::ToggleShuffle => {
                let seed = self.next_seed();
                let on = !self.view.queue.shuffle();
                self.queue_mut().set_shuffle(on, seed);
            }
            PlaybackCmd::CycleRepeat => self.queue_mut().cycle_repeat(),
            PlaybackCmd::ReplaceTrack { old, new, restart } => {
                let was_current = self.view.queue.current().is_some_and(|t| t.id == old);
                let stale = |t: &Track| t.id == old && *t != *new;
                if self.view.queue.entries().any(|(_, t)| stale(t)) {
                    self.queue_mut().update_tracks(|t| {
                        let hit = stale(t);
                        if hit {
                            *t = (*new).clone();
                        }
                        hit
                    });
                    if restart && was_current {
                        self.start_current(now, effects);
                    }
                }
            }
            PlaybackCmd::HealFailed(old) => {
                if self.view.queue.current().is_some_and(|t| t.id == old) {
                    self.give_up(
                        "Questo brano non è più disponibile sul server e non l'ho ritrovato nel catalogo."
                            .into(),
                        now,
                        effects,
                    );
                }
            }
            PlaybackCmd::PatchCovers(fresh) => {
                let stale = |t: &Track| fresh.get(&t.id).is_some_and(|cover| t.cover_url != *cover);
                if self.view.queue.entries().any(|(_, t)| stale(t)) {
                    self.queue_mut().update_tracks(|t| taste::patch_covers(std::slice::from_mut(t), &fresh));
                }
            }
            PlaybackCmd::Group(on) => self.group = on,
            PlaybackCmd::Align(align) => self.align(*align, now, effects),
            PlaybackCmd::Save => self.persist = true,
            PlaybackCmd::Lyrics(on) => {
                self.lyrics_wanted = on;
                self.sync_lyrics(true, effects);
            }
            PlaybackCmd::PlayAlbum(id) => {
                let ticket = self.next_ticket();
                effects.push(Effect::Run(effect::Job::Playback(Job::Album {
                    api: self.api.clone(),
                    id,
                    ticket,
                })));
            }
            PlaybackCmd::StartRadio(start) => {
                let ticket = self.next_ticket();
                effects.push(Effect::Run(effect::Job::Playback(Job::Radio {
                    api: self.api.clone(),
                    start,
                    ticket,
                })));
            }
            PlaybackCmd::PlayMix(index) => {
                let tracks =
                    self.feed.as_deref().and_then(|feed| feed.mixes.get(index)).map(|m| m.tracks.clone());
                if let Some(tracks) = tracks.filter(|tracks| !tracks.is_empty()) {
                    self.next_ticket();
                    self.play_all(tracks, now, effects);
                }
            }
            PlaybackCmd::Artwork(art) => self.system.set_art(*art),
        }
        self.sync(now, effects);
    }

    pub(crate) fn fire(&mut self, timer: Timer, now: Instant, effects: &mut Vec<Effect>) {
        self.last_now = Some(now);
        match timer {
            Timer::Tick => {
                self.ticking = false;
                if self.view.is_playing() {
                    effects.push(Effect::Audio(AudioOp::Poll));
                }
            }
            Timer::RetryLoad => {
                self.retry_load_armed = false;
                if let PlaybackState::Loading { track_id } = self.view.state
                    && self.view.queue.current().is_some_and(|t| t.id == track_id)
                {
                    effects.push(Effect::Run(effect::Job::Playback(Job::Load {
                        api: self.api.clone(),
                        track_id,
                        quality: self.load_quality(),
                        generation: self.view.generation,
                        local: None,
                    })));
                }
            }
        }
        self.sync(now, effects);
    }

    pub(crate) fn done(&mut self, done: Done, now: Instant, effects: &mut Vec<Effect>) {
        self.last_now = Some(now);
        match done {
            Done::Loaded { generation, result, lost } => {
                if let Some(reason) = lost
                    && generation == self.view.generation
                    && let Some(track) = self.view.queue.current()
                {
                    self.lost_files.push((track.id, reason));
                }
                self.loaded(generation, result, now, effects);
            }
            Done::Warmed { track_id, quality, result } => {
                if result.as_ref().is_err_and(is_rate_limited) {
                    let retry_after = self.take_retry_after();
                    self.record_warm_cooldown(retry_after);
                }
                // If it does not succeed, the track opens normally when it starts.
                self.warm.finish(track_id, quality, result.ok());
            }
            Done::Autoplay { ticket, result } => {
                self.autoplay_loaded(ticket, result.map(|page| *page), now, effects);
            }
            Done::Lyrics { track_id, result } => {
                // The text of a track already past is not shown.
                if self.view.lyrics.track == Some(track_id) {
                    let state = match result {
                        Ok(text) => LyricsState::Ready(text),
                        Err(err) => LyricsState::Failed(err),
                    };
                    self.view_mut().lyrics.state = state;
                }
            }
            Done::Album { ticket, result } => {
                if ticket != self.ticket {
                    return self.sync(now, effects);
                }
                match result {
                    Ok(album) if !album.tracks.is_empty() => {
                        self.raise(PlaybackEvent::AlbumStarted);
                        self.play_all(album.tracks, now, effects);
                    }
                    Ok(_) => {}
                    Err(err) => self.raise(PlaybackEvent::PlayFailed(err)),
                }
            }
            Done::Radio { ticket, start, result } => {
                if ticket != self.ticket {
                    return self.sync(now, effects);
                }
                // If the artist does not answer, the radio starts anyway, from the recent catalog.
                let own = result.map(|page| page.tracks).unwrap_or_default();
                let seed = self.next_seed();
                let own = taste::filter_tracks(&own, &self.excluded_taste);
                let pool = taste::filter_tracks(self.pool.as_deref().unwrap_or(&[]), &self.excluded_taste);
                let queue = taste::radio(&start, &own, &pool, RADIO_SIZE, seed);
                self.raise(PlaybackEvent::RadioStarted(Arc::new(*start)));
                self.play_all(queue, now, effects);
            }
        }
        self.sync(now, effects);
    }

    pub(crate) fn audio(&mut self, fact: AudioFact, now: Instant, effects: &mut Vec<Effect>) {
        self.last_now = Some(now);
        match fact {
            AudioFact::Started(result) => self.started(result, now, effects),
            AudioFact::Position(position) => {
                if self.view.state == PlaybackState::Paused && self.view.clock.position != position {
                    self.set_clock(Clock::paused(position, now));
                    self.persist = true;
                }
            }
            AudioFact::Polled { position, finished, seek_failed, measured_auto_eq } => {
                if let Some((track_id, gains)) = measured_auto_eq {
                    let clamped = eq::clamp_auto_gains(gains);
                    self.auto_eq_cache.insert(track_id, clamped);
                    if self.view.equalizer.enabled
                        && self.view.equalizer.auto_eq
                        && self.view.queue.current().is_some_and(|t| t.id == track_id)
                        && self.view.auto_eq_gains != Some(clamped)
                    {
                        self.view_mut().auto_eq_gains = Some(clamped);
                    }
                }
                self.polled(position, finished, seek_failed, now, effects);
            }
            AudioFact::VoiceStarted(_) | AudioFact::VoicePlaying(_) => {}
        }
        self.sync(now, effects);
    }

    /// The core stops: the audio goes silent, the connections of the warm tracks close, and the listening time
    /// reaches the library before the settings write for the last time.
    pub(crate) fn close(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        self.last_now = Some(now);
        // The last save keeps where the entry was, so the next start resumes it there.
        if self.view.is_active()
            && let Some(track) = self.view.queue.current()
        {
            self.resume = Some((track.id, self.view.clock.at(now)));
            self.persist = true;
        }
        self.stop(now, effects);
        self.warm.clear();
        self.flush_listened();
        self.sync(now, effects);
    }

    // ---------- View ----------

    /// The view to change: copied if a frontend still holds the previous one. It is called only
    /// when something really changes.
    fn view_mut(&mut self) -> &mut PlaybackView {
        Arc::make_mut(&mut self.view)
    }

    /// The queue to change. A queue that changes is saved.
    fn queue_mut(&mut self) -> &mut Queue {
        self.persist = true;
        Arc::make_mut(&mut self.view_mut().queue)
    }

    fn set_state(&mut self, state: PlaybackState) {
        if self.view.state != state {
            self.view_mut().state = state;
        }
    }

    fn set_clock(&mut self, clock: Clock) {
        if self.view.clock != clock {
            self.view_mut().clock = clock;
        }
    }

    fn raise(&mut self, event: PlaybackEvent) {
        self.events += 1;
        let seq = self.events;
        self.view_mut().event = Some(Raised { seq, event });
    }

    fn next_seed(&mut self) -> u64 {
        self.seed = next_seed(self.seed);
        self.seed
    }

    /// After each input: the tick, the current track's text and what the system shows.
    fn sync(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        self.top_up(effects);
        self.sync_tick(effects);
        self.sync_lyrics(false, effects);
        self.system.sync(&self.view, now, effects);
    }

    /// Loads the current track's text if a frontend shows it and it is not already that one (or, with
    /// `retry`, if it did not arrive). Called at each input: without news it compares and that is all.
    fn sync_lyrics(&mut self, retry: bool, effects: &mut Vec<Effect>) {
        if !self.lyrics_wanted {
            return;
        }
        let Some(track_id) = self.view.queue.current().map(|t| t.id) else { return };
        let held = self.view.lyrics.track == Some(track_id);
        let failed = matches!(self.view.lyrics.state, LyricsState::Failed(_));
        if held && !(retry && failed) {
            return;
        }
        self.view_mut().lyrics = LyricsView { track: Some(track_id), state: LyricsState::Loading };
        effects.push(Effect::Run(effect::Job::Playback(Job::Lyrics { api: self.api.clone(), track_id })));
    }

    /// A new request for an album or a radio: the replies of the earlier ones no longer count.
    fn next_ticket(&mut self) -> u64 {
        self.ticket += 1;
        // A request for the old queue's automatic playback no longer counts.
        self.autoplay_ask = None;
        self.ticket
    }

    /// Replaces the queue with `tracks` and starts the first.
    fn play_all(&mut self, tracks: Vec<Track>, now: Instant, effects: &mut Vec<Effect>) {
        let seed = self.next_seed();
        self.queue_mut().replace(tracks, 0, seed);
        self.start_current(now, effects);
    }

    /// The tick runs only while playing: it arms it when it starts, cancels it when it ends.
    fn sync_tick(&mut self, effects: &mut Vec<Effect>) {
        let playing = self.view.is_playing();
        let key = TimerKey::Playback(Timer::Tick);
        if playing && !self.ticking {
            self.ticking = true;
            effects.push(Effect::Timer { key, after: TICK });
        } else if !playing && self.ticking {
            self.ticking = false;
            effects.push(Effect::CancelTimer(key));
        }
    }

    /// The time of `now` in seconds since 1970.
    fn wall(&self, now: Instant) -> u64 {
        let origin = self.origin.unwrap_or(now);
        self.unix.saturating_add(now.saturating_duration_since(origin).as_secs())
    }

    // ---------- Transitions ----------

    /// Loads and starts the queue's current track.
    fn start_current(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        let Some(track_id) = self.view.queue.current().map(|t| t.id) else {
            self.stop(now, effects);
            return;
        };
        effects.push(Effect::Audio(AudioOp::Stop));
        self.remember_recent(track_id);
        let generation = self.begin_loading(track_id, now, effects);
        let quality = self.view.quality;
        // A track downloaded to the device plays from its file: it takes precedence over the buffer of an
        // earlier listen and over the warm head (which for it is not even prepared).
        let local = self.local.get(&track_id).cloned();
        if local.is_none() {
            if let Some((cached_id, cached_quality, stream)) = &self.cached
                && *cached_id == track_id
                && *cached_quality == quality
                && !stream.is_cancelled()
            {
                let stream = stream.clone();
                self.loaded(generation, Ok(stream), now, effects);
                return;
            }
            if let Some(stream) = self.warm.take(track_id, quality) {
                self.loaded(generation, Ok(stream), now, effects);
                return;
            }
        }
        let api = self.api.clone();
        effects.push(Effect::Run(effect::Job::Playback(Job::Load {
            api,
            track_id,
            quality,
            generation,
            local,
        })));
    }

    /// Starts a load: returns its number. The replies of superseded loads are
    /// ignored.
    fn begin_loading(&mut self, track_id: Uuid, now: Instant, effects: &mut Vec<Effect>) -> u64 {
        self.flush_listened();
        self.starting = None;
        self.resume = None;
        self.held = std::mem::take(&mut self.hold_next);
        self.stop_after = None;
        self.last_polled = Duration::ZERO;
        self.load_rate_limit_retries = 0;
        self.load_retries = 0;
        self.other_quality = None;
        if std::mem::take(&mut self.retry_load_armed) {
            effects.push(Effect::CancelTimer(TimerKey::Playback(Timer::RetryLoad)));
        }
        let view = self.view_mut();
        view.generation += 1;
        view.state = PlaybackState::Loading { track_id };
        view.clock = Clock::paused(Duration::ZERO, now);
        view.play_counted = false;
        view.generation
    }

    /// The track starts: it joins the recent ones that automatic playback does not offer again.
    fn remember_recent(&mut self, track_id: Uuid) {
        self.recent.retain(|id| *id != track_id);
        self.recent.push_back(track_id);
        if self.recent.len() > RECENT_TRACKS {
            self.recent.pop_front();
        }
    }

    /// The open track of load `generation` has arrived, or did not open.
    fn loaded(
        &mut self,
        generation: u64,
        result: Result<StreamBuffer, AppError>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if generation != self.view.generation {
            return;
        }
        match result {
            Ok(stream) => {
                let Some(track_id) = self.view.queue.current().map(|t| t.id) else {
                    self.set_state(PlaybackState::Error(AppError::AudioDecode.to_string()));
                    return;
                };
                let cached_auto_eq = self.auto_eq_cache.get(track_id);
                if self.view.equalizer.enabled && self.view.equalizer.auto_eq {
                    let next = Some(cached_auto_eq.unwrap_or([0.0; eq::BANDS]));
                    if self.view.auto_eq_gains != next {
                        self.view_mut().auto_eq_gains = next;
                    }
                }
                self.starting = Some((track_id, self.load_quality(), stream.clone()));
                effects.push(Effect::Audio(AudioOp::Play {
                    stream,
                    volume: self.view.volume,
                    hold: self.held,
                    track_id,
                    cached_auto_eq,
                }));
            }
            Err(err) if err.is_not_found() => self.find_again(err, now, effects),
            Err(err) if is_rate_limited(&err) => {
                let retry_after = self.take_retry_after();
                self.record_warm_cooldown(retry_after);
                if self.load_rate_limit_retries < MAX_LOAD_RATE_LIMIT_RETRIES {
                    let wait = stream_rate_limit_wait(self.load_rate_limit_retries, retry_after);
                    self.load_rate_limit_retries += 1;
                    self.retry_load_armed = true;
                    effects.push(Effect::Timer { key: TimerKey::Playback(Timer::RetryLoad), after: wait });
                } else {
                    self.set_state(PlaybackState::Error(err.to_string()));
                }
            }
            Err(err) => self.recover(err, now, effects),
        }
    }

    /// The quality the current track is asked for in: the chosen one, unless that version did not play.
    fn load_quality(&self) -> Quality {
        self.other_quality.unwrap_or(self.view.quality)
    }

    /// The current track did not open. Everything that can still make it play is tried, in order: the same
    /// request again if the failure may pass, the other quality (a version may be missing or broken alone),
    /// the same song found again in the official catalogue, and only then the next track of the queue.
    fn recover(&mut self, err: AppError, now: Instant, effects: &mut Vec<Effect>) {
        let passing = match &err {
            AppError::Network | AppError::Timeout => true,
            AppError::Api { status, .. } => *status >= 500,
            _ => false,
        };
        if passing && let Some(wait) = LOAD_RETRY_WAITS.get(self.load_retries as usize) {
            self.load_retries += 1;
            self.retry_load_armed = true;
            effects.push(Effect::Timer { key: TimerKey::Playback(Timer::RetryLoad), after: *wait });
            return;
        }
        if matches!(err, AppError::Network | AppError::Timeout | AppError::AudioDevice) {
            // The connection or the sound output, not the track: the next one would fail the same way.
            self.set_state(PlaybackState::Error(err.to_string()));
            return;
        }
        let Some(track_id) = self.view.queue.current().map(|t| t.id) else {
            self.set_state(PlaybackState::Error(err.to_string()));
            return;
        };
        if self.other_quality.is_none() {
            let other = match self.view.quality {
                Quality::Lossless => Quality::Standard,
                Quality::Standard => Quality::Lossless,
            };
            self.other_quality = Some(other);
            self.set_state(PlaybackState::Loading { track_id });
            effects.push(Effect::Run(effect::Job::Playback(Job::Load {
                api: self.api.clone(),
                track_id,
                quality: other,
                generation: self.view.generation,
                local: None,
            })));
            return;
        }
        self.find_again(err, now, effects);
    }

    /// The server does not have this track any more, or has no version of it that plays: the catalogue looks
    /// for the same song again, once per track. A second time, the queue goes on.
    fn find_again(&mut self, err: AppError, now: Instant, effects: &mut Vec<Effect>) {
        match self.view.queue.current().cloned().filter(|track| self.healing.insert(track.id)) {
            Some(track) => {
                self.set_state(PlaybackState::Loading { track_id: track.id });
                self.heal.push(Arc::new(track));
            }
            None => self.give_up(err.to_string(), now, effects),
        }
    }

    /// Nothing made the current track play: the next one starts, with a notice, so one broken track never
    /// stops the music. It stays in error when there is nothing after it, when the music is shared with a
    /// group (the group decides the track) or after [`MAX_SKIPS_IN_A_ROW`].
    fn give_up(&mut self, message: String, now: Instant, effects: &mut Vec<Effect>) {
        let next = self.view.queue.upcoming().next().is_some();
        let Some(track) = self.view.queue.current().cloned().filter(|_| next) else {
            self.set_state(PlaybackState::Error(message));
            return;
        };
        if self.group || self.skipped >= MAX_SKIPS_IN_A_ROW {
            self.set_state(PlaybackState::Error(message));
            return;
        }
        self.skipped += 1;
        // A set of the DJ whose first track is broken still waits for the voice.
        self.hold_next = self.held;
        self.raise(PlaybackEvent::Skipped(Arc::new(track)));
        if self.queue_mut().advance(Advance::Skip).is_some() {
            self.start_current(now, effects);
        } else {
            self.set_state(PlaybackState::Error(message));
        }
    }

    /// The audio has run out of samples because the download broke, well before the end of the track: it is
    /// opened again and resumes where it was. `false` if the track had really finished.
    fn resume_cut_off(&mut self, position: Duration, now: Instant, effects: &mut Vec<Effect>) -> bool {
        let Some(track) = self.view.queue.current() else { return false };
        let (track, length) = (track.id, track.duration());
        let broken = self.cached.as_ref().is_some_and(|(id, _, stream)| *id == track && stream.is_failed());
        if !broken || position + CUT_OFF_MARGIN >= length {
            return false;
        }
        let times = self.cut_off.filter(|(id, _)| *id == track).map_or(0, |(_, times)| times);
        if times >= MAX_CUT_OFFS {
            return false;
        }
        self.cached = None;
        self.start_current(now, effects);
        self.cut_off = Some((track, times + 1));
        self.target = Some(Target { track, position, playing: true, seek: None });
        true
    }

    /// The audio output has answered the request to start the track.
    fn started(&mut self, result: Result<(), AppError>, now: Instant, effects: &mut Vec<Effect>) {
        let Some((track_id, quality, stream)) = self.starting.take() else { return };
        if let Err(err) = result {
            if stream.is_file() {
                // A downloaded file that does not decode (changed without changing its weight): it is marked
                // lost and the track starts from the network, once (this load has no `local`).
                self.lost_files.push((track_id, LostReason::Changed));
                let api = self.api.clone();
                let generation = self.view.generation;
                effects.push(Effect::Run(effect::Job::Playback(Job::Load {
                    api,
                    track_id,
                    quality,
                    generation,
                    local: None,
                })));
                return;
            }
            self.recover(err, now, effects);
            return;
        }
        self.skipped = 0;
        // The previous track's download, if it has not finished, is no longer needed.
        if let Some((previous_id, _, previous)) = self.cached.replace((track_id, quality, stream))
            && previous_id != track_id
            && !previous.is_complete()
        {
            previous.cancel();
        }
        let held = self.held;
        let view = self.view_mut();
        // A held track is open and waiting: paused at the start, until the DJ lets it go.
        view.state = if held { PlaybackState::Paused } else { PlaybackState::Playing };
        view.clock =
            if held { Clock::paused(Duration::ZERO, now) } else { Clock::running(Duration::ZERO, now) };
        view.started = view.generation;
        self.persist = true;
        if let Some(track) = self.view.queue.current().cloned() {
            self.library.push(LibraryCmd::RememberListen(track));
        }
        self.warm_ahead(effects);
        // A track of the group: one moves to the shared position and, if the group is paused, one
        // stops there. A track different from the one expected discards the reference.
        if let Some(target) = self.target.take()
            && let Some(current) = self.view.queue.current()
            && current.id == target.track
        {
            // A shared link's point is counted from now: the load took time.
            let position = target
                .seek
                .map_or(target.position, |seek| resolve_deep_seek(seek, now_epoch_ms(), current.duration_ms));
            if target.seek.is_none() || !position.is_zero() {
                self.seek_to(position, now, effects);
            }
            if !target.playing {
                self.pause(now, effects);
            }
        }
    }

    fn toggle(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        match self.view.state {
            PlaybackState::Playing => self.pause(now, effects),
            PlaybackState::Paused => self.resume(now, effects),
            PlaybackState::Stopped | PlaybackState::Error(_) => {
                // After a restart the entry resumes where the last save left it.
                let resume = self.resume.take();
                self.start_current(now, effects);
                if let Some((track, position)) = resume
                    && self.view.queue.current().is_some_and(|current| current.id == track)
                {
                    self.target = Some(Target { track, position, playing: true, seek: None });
                }
            }
            PlaybackState::Loading { .. } => {}
        }
    }

    /// From paused to playing, where it was. It also frees a held track.
    fn resume(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        // A timer expired at a time while the music was stopped must not stop it at the resume.
        if self.view.sleep.is_some_and(|timer| timer.expired(now)) {
            self.view_mut().sleep = None;
        }
        self.held = false;
        effects.push(Effect::Audio(AudioOp::Resume));
        let position = self.view.clock.position;
        self.set_state(PlaybackState::Playing);
        self.set_clock(Clock::running(position, now));
    }

    /// The held track goes: if it has opened it fades in, if not it will play as soon as it opens.
    fn release(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        if !std::mem::take(&mut self.held) {
            return;
        }
        match self.view.state {
            PlaybackState::Paused => self.resume(now, effects),
            // Already opened silent, the answer not yet here: the audio runs this after the opening and
            // the answer then finds the track playing.
            PlaybackState::Loading { .. } if self.starting.is_some() => {
                effects.push(Effect::Audio(AudioOp::Resume));
            }
            _ => {}
        }
    }

    fn pause(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        effects.push(Effect::Audio(AudioOp::Pause));
        let position = self.view.clock.at(now);
        self.set_state(PlaybackState::Paused);
        self.set_clock(Clock::paused(position, now));
        // A pause is a good moment to remember where the entry is.
        self.persist = true;
        self.flush_listened();
    }

    fn stop(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        effects.push(Effect::Audio(AudioOp::Stop));
        self.flush_listened();
        self.held = false;
        self.starting = None;
        self.load_rate_limit_retries = 0;
        if std::mem::take(&mut self.retry_load_armed) {
            effects.push(Effect::CancelTimer(TimerKey::Playback(Timer::RetryLoad)));
        }
        // A request for automatic playback still in flight no longer counts.
        self.autoplay_ask = None;
        self.set_state(PlaybackState::Stopped);
        // Already stopped and at zero: the clock is not re-anchored, otherwise a command with no effect
        // would publish a new view for nothing.
        if self.view.clock.playing || !self.view.clock.position.is_zero() {
            self.set_clock(Clock::paused(Duration::ZERO, now));
        }
    }

    fn skip(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        if self.queue_mut().advance(Advance::Skip).is_some() {
            self.start_current(now, effects);
        } else {
            // «Successivo» on the last track goes on with automatic playback, like the end of the track.
            self.queue_ended(now, effects);
        }
    }

    fn seek_to(&mut self, target: Duration, now: Instant, effects: &mut Vec<Effect>) {
        effects.push(Effect::Audio(AudioOp::Seek(target)));
        self.last_polled = target;
        let clock =
            if self.view.is_playing() { Clock::running(target, now) } else { Clock::paused(target, now) };
        let view = self.view_mut();
        view.clock = clock;
        view.seeks += 1;
    }

    fn set_volume(&mut self, level: f32, effects: &mut Vec<Effect>) {
        let volume = if level.is_finite() { level.clamp(0.0, 1.0) } else { self.view.volume };
        let muted = self.before_mute.is_some();
        if self.view.volume != volume || self.view.muted != muted {
            let view = self.view_mut();
            view.volume = volume;
            view.muted = muted;
        }
        effects.push(Effect::Audio(AudioOp::Volume(volume)));
    }

    fn set_equalizer(&mut self, settings: eq::Settings, effects: &mut Vec<Effect>) {
        let settings = settings.clamped();
        if self.view.equalizer != settings {
            self.view_mut().equalizer = settings;
            effects.push(Effect::Audio(AudioOp::Equalizer(settings)));
        }
    }

    fn sync_auto_eq_view(&mut self, effects: &mut Vec<Effect>) {
        let next = if self.view.equalizer.enabled && self.view.equalizer.auto_eq {
            if let Some(track_id) = self.view.queue.current().map(|t| t.id) {
                if let Some(cached) = self.auto_eq_cache.get(track_id) {
                    effects.push(Effect::Audio(AudioOp::AutoEqCurve { track_id, gains: cached }));
                    Some(cached)
                } else {
                    Some([0.0; eq::BANDS])
                }
            } else {
                Some([0.0; eq::BANDS])
            }
        } else {
            None
        };
        if self.view.auto_eq_gains != next {
            self.view_mut().auto_eq_gains = next;
        }
    }

    // ---------- Group (jam) ----------

    /// Aligns playback to the group: same track and same position, or the track changes.
    fn align(&mut self, align: Align, now: Instant, effects: &mut Vec<Effect>) {
        let Align { tracks, index, position, playing } = align;
        if let Some(tracks) = tracks {
            let seed = self.next_seed();
            let queue = self.queue_mut();
            queue.set_shuffle(false, seed);
            queue.replace(tracks, index, seed);
        }
        let Some(track) = self.view.queue.entries().nth(index).map(|(_, t)| t.id) else { return };
        let target = Target { track, position, playing, seek: None };
        // The track is already loading: it is enough to remember the position, without starting again.
        if let PlaybackState::Loading { track_id } = self.view.state
            && track_id == track
        {
            self.target = Some(target);
            return;
        }
        let same_track = self.view.queue.current().map(|t| t.id) == Some(track)
            && self.view.queue.position() == Some(index);
        if !same_track || !self.view.is_active() {
            self.queue_mut().jump(index);
            self.target = Some(target);
            self.start_current(now, effects);
            return;
        }
        let local_ms = crate::jam::millis(self.view.clock.at(now));
        if crate::jam::drifted(local_ms, crate::jam::millis(position)) {
            self.seek_to(position, now, effects);
        }
        if playing != self.view.is_playing() {
            self.toggle(now, effects);
        }
    }

    /// Applies an incoming LAN Connect transfer at the exact handed-off queue, index, and position.
    fn transfer_in(
        &mut self,
        tracks: Vec<Track>,
        index: usize,
        position: Duration,
        playing: bool,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if tracks.is_empty() {
            return;
        }
        self.next_ticket();
        let clamped_index = index.min(tracks.len().saturating_sub(1));
        let target_track_id = tracks[clamped_index].id;
        let already_same = self.view.is_active()
            && self.view.queue.position() == Some(clamped_index)
            && self.view.queue.current().is_some_and(|t| t.id == target_track_id)
            && self.view.queue.len() == tracks.len()
            && self
                .view
                .queue
                .entries()
                .zip(tracks.iter())
                .all(|((_, existing), incoming)| existing.id == incoming.id);
        if already_same {
            if let PlaybackState::Loading { track_id } = self.view.state
                && track_id == target_track_id
            {
                self.target = Some(Target { track: target_track_id, position, playing, seek: None });
                return;
            }
            self.seek_to(position, now, effects);
            if playing != self.view.is_playing() {
                self.toggle(now, effects);
            }
            return;
        }
        let seed = self.next_seed();
        let queue = self.queue_mut();
        queue.set_shuffle(false, seed);
        queue.replace(tracks, clamped_index, seed);
        self.target = Some(Target { track: target_track_id, position, playing, seek: None });
        self.start_current(now, effects);
    }

    // ---------- Tick ----------

    fn polled(
        &mut self,
        position: Duration,
        finished: bool,
        seek_failed: bool,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if seek_failed {
            self.raise(PlaybackEvent::SeekFailed);
        }
        if !self.view.is_playing() {
            return;
        }
        if finished {
            let reached = position.max(self.last_polled);
            if !self.resume_cut_off(reached, now, effects) {
                self.track_ended(now, effects);
            }
            return;
        }
        // Listened time follows the audio's real position: a seek is a jump, not listening, and
        // an output that does not advance (no sample read) counts for nothing.
        let heard = position.checked_sub(self.last_polled).filter(|step| *step <= LISTENED_STEP);
        self.last_polled = position;
        self.listened_ms = self.listened_ms.saturating_add(heard.map_or(0, |step| step.as_millis() as u64));
        self.count_play(position, now);
        if self.sleep_due(now) {
            self.pause(now, effects);
            self.raise(PlaybackEvent::SleepStopped);
            return;
        }
        if self.view.clock.drifted(position, now) {
            self.set_clock(Clock::running(position, now));
        }
        self.prefetch_next(position, effects);
        if self.listened_ms >= LISTENED_FLUSH_MS {
            self.flush_listened();
        }
    }

    /// A track counts as listened to after 30 seconds (or half, if it is shorter): skipping it does not count it.
    fn count_play(&mut self, position: Duration, now: Instant) {
        if self.view.play_counted {
            return;
        }
        let Some(track) = self.view.queue.current() else { return };
        if !heard_enough(position, track.duration()) {
            return;
        }
        let track = track.clone();
        self.view_mut().play_counted = true;
        if self.excluded_taste.contains(&track.id) {
            return;
        }
        let at = self.wall(now);
        self.listens.push(track.id);
        self.library.push(LibraryCmd::CountPlay { track, at });
    }

    /// The timed timer has expired: `true` if the music must stop.
    fn sleep_due(&mut self, now: Instant) -> bool {
        if !self.view.sleep.is_some_and(|timer| timer.expired(now)) {
            return false;
        }
        self.view_mut().sleep = None;
        true
    }

    /// The track has ended: it goes to the next one, or to automatic playback at the end of the queue.
    fn track_ended(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        if self.autoplay_ask.is_some_and(|ask| ask.waiting) {
            return;
        }
        // The timer was "at the end of the track": it stops here, and Play restarts from the next track.
        if self.view.sleep.is_some_and(|timer| timer.choice == SleepChoice::EndOfTrack) {
            self.view_mut().sleep = None;
            self.stop_after = None;
            self.stop(now, effects);
            let _ = self.queue_mut().advance(Advance::Finished);
            self.raise(PlaybackEvent::SleepStopped);
            return;
        }
        // Asked to stop here (the DJ's next set takes the place of the next track): no sound is left behind.
        if self
            .stop_after
            .take()
            .is_some_and(|track| self.view.queue.current().is_some_and(|t| t.id == track))
        {
            self.stop(now, effects);
            return;
        }
        if self.queue_mut().advance(Advance::Finished).is_some() {
            self.start_current(now, effects);
        } else {
            self.queue_ended(now, effects);
        }
    }

    /// Automatic playback is on and nothing stops it: not in a jam (the queue belongs to the group), and not
    /// with a repeat mode, which is the listener's own plan for the queue.
    fn autoplay_wanted(&self) -> bool {
        self.view.autoplay && !self.group && self.view.queue.repeat() == Repeat::Off
    }

    /// The queue has ended: with automatic playback on it goes on with other tracks, which are usually
    /// already queued (`top_up`). Otherwise the music stops. Meanwhile the audio has ended, and the state says
    /// so: the track no longer plays.
    fn queue_ended(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        let Some(track_id) = self.view.queue.current().map(|t| t.id) else {
            self.stop(now, effects);
            return;
        };
        if !self.autoplay_wanted() {
            self.stop(now, effects);
            return;
        }
        effects.push(Effect::Audio(AudioOp::Stop));
        self.flush_listened();
        self.set_state(PlaybackState::Loading { track_id });
        self.set_clock(Clock::paused(Duration::ZERO, now));
        if let Some(ask) = &mut self.autoplay_ask {
            // The request made ahead is still on its way: its answer carries on from here.
            ask.waiting = true;
        } else if self.autoplay_tried == Some((self.ticket, track_id)) {
            // Asked already for this track and nothing came: only what is on the device is left.
            self.autoplay_finish(Vec::new(), true, now, effects);
        } else {
            self.ask_autoplay(true, track_id, effects);
        }
    }

    /// Asks the server for tracks like the last one of the queue. `waiting`: the music has stopped for it.
    fn ask_autoplay(&mut self, waiting: bool, current: Uuid, effects: &mut Vec<Effect>) {
        let Some(last) = self.view.queue.entries().last().map(|(_, t)| t.artist.id) else { return };
        self.autoplay_tried = Some((self.ticket, current));
        self.autoplay_ask = Some(AutoplayAsk { ticket: self.ticket, waiting });
        let job = Job::Autoplay { api: self.api.clone(), artist: last, ticket: self.ticket };
        effects.push(Effect::Run(effect::Job::Playback(job)));
    }

    /// Whether songs the listener chose are still to come to the queue.
    pub(crate) fn set_more_coming(&mut self, more: bool) {
        self.more_coming = more;
    }

    /// While a track plays and the queue is running out (`AUTOPLAY_TOP_UP` left or fewer), the tracks to come
    /// are asked for ahead, so «Prossimo» is never empty and the end of a track does not wait for the network.
    /// Once for each track: a failure or an empty answer is not repeated at every tick.
    fn top_up(&mut self, effects: &mut Vec<Effect>) {
        if !self.view.is_active()
            || self.more_coming
            || self.autoplay_ask.is_some()
            || !self.autoplay_wanted()
        {
            return;
        }
        let Some(current) = self.view.queue.current().map(|t| t.id) else { return };
        if self.autoplay_tried == Some((self.ticket, current)) {
            return;
        }
        if self.view.queue.upcoming().take(AUTOPLAY_TOP_UP + 1).count() > AUTOPLAY_TOP_UP {
            return;
        }
        self.ask_autoplay(false, current, effects);
    }

    /// The tracks on the device that are not queued or recent: what automatic playback falls back to when the
    /// server cannot be reached.
    fn offline_tracks(&mut self, skip: &HashSet<Uuid>) -> Vec<Track> {
        let mut found: Vec<Track> = self
            .saved
            .iter()
            .filter(|saved| {
                self.local.contains_key(&saved.track.id)
                    && !skip.contains(&saved.track.id)
                    && !self.excluded_taste.contains(&saved.track.id)
            })
            .map(|saved| saved.track.clone())
            .collect();
        let seed = self.next_seed();
        taste::shuffle(&mut found, seed);
        found.truncate(AUTOPLAY_COUNT);
        found
    }

    fn autoplay_loaded(
        &mut self,
        ticket: u64,
        result: Result<ArtistPage, AppError>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        // Meanwhile something else was chosen: the tracks that arrived are no longer needed.
        let Some(ask) = self.autoplay_ask.filter(|ask| ask.ticket == ticket && ticket == self.ticket) else {
            return;
        };
        self.autoplay_ask = None;
        self.autoplay_offline = matches!(result, Err(AppError::Network | AppError::Timeout));
        let fresh = match result {
            Ok(page) => self.autoplay_pick(page.tracks),
            Err(_) => Vec::new(),
        };
        self.autoplay_finish(fresh, ask.waiting, now, effects);
    }

    /// The queue's tracks, recent ones, and taste-excluded tracks, which automatic playback does not offer.
    fn autoplay_skip(&self) -> HashSet<Uuid> {
        let queued = self.view.queue.entries().map(|(_, t)| t.id);
        queued.chain(self.recent.iter().copied()).chain(self.excluded_taste.iter().copied()).collect()
    }

    /// A radio from the last track of the queue: the artist's `own` tracks and the recent catalogue, minus
    /// what is queued or recent.
    fn autoplay_pick(&mut self, own: Vec<Track>) -> Vec<Track> {
        let Some(last) = self.view.queue.entries().last().map(|(_, t)| t.clone()) else { return Vec::new() };
        let skip = self.autoplay_skip();
        let seed = self.next_seed();
        let pool = self.pool.clone();
        taste::autoplay(&last, &own, pool.as_deref().unwrap_or(&[]), &skip, AUTOPLAY_COUNT, seed)
    }

    /// Queues what automatic playback found (the device's own tracks when the server gave none) and, if the
    /// music was waiting at the end of the queue, goes on with the first of them; with nothing to play it stops.
    fn autoplay_finish(
        &mut self,
        mut fresh: Vec<Track>,
        waiting: bool,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        // Only without a server: a server that answered with nothing new must not bring back the same downloaded
        // song every time (with one download, that song alone).
        if fresh.is_empty() && self.autoplay_offline {
            let skip = self.autoplay_skip();
            fresh = self.offline_tracks(&skip);
        }
        if fresh.is_empty() {
            if waiting {
                self.stop(now, effects);
            }
            return;
        }
        let queue = self.queue_mut();
        for track in fresh {
            queue.enqueue(track);
        }
        if !waiting {
            return;
        }
        self.raise(PlaybackEvent::AutoplayAdded);
        if self.queue_mut().advance(Advance::Finished).is_some() {
            self.start_current(now, effects);
        } else {
            self.stop(now, effects);
        }
    }

    // ---------- Warm tracks ----------

    /// In the last seconds of a track it has the next one of the queue downloaded whole (its head
    /// is already warm), so it starts without waiting.
    fn prefetch_next(&mut self, position: Duration, effects: &mut Vec<Effect>) {
        let (Some(current), Some(next)) = (self.view.queue.current(), self.view.queue.peek_next()) else {
            return;
        };
        let remaining = current.duration().saturating_sub(position);
        if current.duration().is_zero() || remaining > PREFETCH_BEFORE_END || next.id == current.id {
            return;
        }
        let (track_id, quality) = (next.id, self.view.quality);
        if self.local.contains_key(&track_id) || self.warm_in_cooldown() {
            return;
        }
        if self.warm.release(track_id, quality) || !self.warm.begin(track_id, quality) {
            return;
        }
        let api = self.api.clone();
        effects.push(Effect::Run(effect::Job::Playback(Job::Warm { api, track_id, quality, whole: true })));
    }

    /// Prepares the head of a track that may be listened to. Does nothing if it is already warm or being opened.
    fn warm_track(&mut self, track_id: Uuid, effects: &mut Vec<Effect>) {
        let quality = self.view.quality;
        let already_playing =
            self.cached.as_ref().is_some_and(|(id, cached, _)| *id == track_id && *cached == quality);
        // A track on the device does not need a warm head from the network.
        if already_playing
            || self.local.contains_key(&track_id)
            || self.warm_in_cooldown()
            || !self.warm.begin(track_id, quality)
        {
            return;
        }
        let api = self.api.clone();
        effects.push(Effect::Run(effect::Job::Playback(Job::Warm { api, track_id, quality, whole: false })));
    }

    /// While a track plays, prepares the next ones of the queue.
    fn warm_ahead(&mut self, effects: &mut Vec<Effect>) {
        let ahead: Vec<Uuid> =
            self.view.queue.upcoming().take(WARM_AHEAD).map(|(_, track)| track.id).collect();
        for id in ahead {
            self.warm_track(id, effects);
        }
    }

    // ---------- Plays ----------

    /// The listening time that the library does not have yet goes to it.
    fn flush_listened(&mut self) {
        if self.listened_ms > 0 {
            self.library.push(LibraryCmd::Listen(std::mem::take(&mut self.listened_ms)));
        }
    }
}

impl Job {
    pub(crate) async fn run(self) -> Done {
        match self {
            Self::Load { api, track_id, quality, generation, local } => {
                let mut lost = None;
                if let Some(file) = local {
                    // The file opens outside the runtime (it reads the disk).
                    let opened = tokio::task::spawn_blocking(move || offline::open_local(&file))
                        .await
                        .unwrap_or(Err(None));
                    match opened {
                        Ok(stream) => return Done::Loaded { generation, result: Ok(stream), lost: None },
                        Err(reason) => lost = reason,
                    }
                }
                let result = match api {
                    Ok(api) => api::stream_audio(api, track_id, quality).await,
                    Err(err) => Err(err),
                };
                Done::Loaded { generation, result, lost }
            }
            Self::Warm { api, track_id, quality, whole } => {
                let result = match api {
                    Ok(api) if whole => api::stream_audio(api, track_id, quality).await,
                    Ok(api) => api::warm_audio(api, track_id, quality).await,
                    Err(err) => Err(err),
                };
                if whole && let Ok(stream) = &result {
                    solco::ahead(track_id, stream);
                }
                Done::Warmed { track_id, quality, result }
            }
            Self::Autoplay { api, artist, ticket } => {
                let result = match api {
                    Ok(api) => api.artist(artist).await.map(Box::new),
                    Err(err) => Err(err),
                };
                Done::Autoplay { ticket, result }
            }
            Self::Lyrics { api, track_id } => {
                let result = match api {
                    // The text is interpreted here, on the runtime, not in the view.
                    Ok(api) => api.lyrics(track_id).await.map(|lyrics| Arc::new(Text::of(&lyrics))),
                    Err(err) => Err(err),
                };
                Done::Lyrics { track_id, result }
            }
            Self::Album { api, id, ticket } => {
                let result = match api {
                    Ok(api) => api.album(id).await.map(Box::new),
                    Err(err) => Err(err),
                };
                Done::Album { ticket, result }
            }
            Self::Radio { api, start, ticket } => {
                let result = match api {
                    Ok(api) => api.artist(start.artist.id).await.map(Box::new),
                    Err(err) => Err(err),
                };
                Done::Radio { ticket, start, result }
            }
        }
    }

    /// If the job is lost, the outcome is a network error: the domain does not keep waiting.
    pub(crate) fn lost(&self) -> Done {
        match self {
            Self::Load { generation, .. } => {
                Done::Loaded { generation: *generation, result: Err(AppError::Network), lost: None }
            }
            Self::Warm { track_id, quality, .. } => {
                Done::Warmed { track_id: *track_id, quality: *quality, result: Err(AppError::Network) }
            }
            Self::Autoplay { ticket, .. } => {
                Done::Autoplay { ticket: *ticket, result: Err(AppError::Network) }
            }
            Self::Lyrics { track_id, .. } => {
                Done::Lyrics { track_id: *track_id, result: Err(AppError::Network) }
            }
            Self::Album { ticket, .. } => Done::Album { ticket: *ticket, result: Err(AppError::Network) },
            Self::Radio { start, ticket, .. } => {
                Done::Radio { ticket: *ticket, start: start.clone(), result: Err(AppError::Network) }
            }
        }
    }
}

/// This domain's step 0 (`characterization/playback.rs` of the client), brought to the reducer: the
/// time is fake (`now` is advanced by the test), the audio is simulated by whoever drives it (the `AudioOp`s
/// are collected, the `AudioFact`s are handed over by hand) and there is no network (the `Job`s are collected).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures;
    use crate::config::CoreConfig;
    use crate::state::system::{DiscordOp, MediaOp};

    fn track(n: u128, seconds: u64) -> Track {
        let mut track = fixtures::track(n);
        track.duration_ms = seconds * 1000;
        track
    }

    fn id(n: u128) -> Uuid {
        fixtures::track(n).id
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn millis(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// The domain with the time and the audio in the test's hands.
    struct Rig {
        playback: Playback,
        now: Instant,
        ops: Vec<AudioOp>,
        jobs: Vec<Job>,
        /// The tick is armed.
        armed: bool,
        /// How many times it has been armed.
        arms: u32,
        media: Vec<MediaOp>,
        discord: Vec<DiscordOp>,
        retry_loads: Vec<Option<Duration>>,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                playback: Playback::new(CoreConfig::default().playback(), None, 7, 1_000),
                now: Instant::now(),
                ops: Vec::new(),
                jobs: Vec::new(),
                armed: false,
                arms: 0,
                media: Vec::new(),
                discord: Vec::new(),
                retry_loads: Vec::new(),
            }
        }

        fn record(&mut self, effects: Vec<Effect>) {
            for effect in effects {
                match effect {
                    Effect::Audio(op) => self.ops.push(op),
                    Effect::Run(effect::Job::Playback(job)) => self.jobs.push(job),
                    Effect::Timer { key: TimerKey::Playback(Timer::Tick), after } => {
                        assert_eq!(after, TICK);
                        self.armed = true;
                        self.arms += 1;
                    }
                    Effect::CancelTimer(TimerKey::Playback(Timer::Tick)) => self.armed = false,
                    Effect::Timer { key: TimerKey::Playback(Timer::RetryLoad), after } => {
                        self.retry_loads.push(Some(after));
                    }
                    Effect::CancelTimer(TimerKey::Playback(Timer::RetryLoad)) => {
                        self.retry_loads.push(None);
                    }
                    Effect::Media(op) => self.media.push(op),
                    Effect::Discord(op) => self.discord.push(op),
                    other => panic!("unexpected effect {other:?}"),
                }
            }
        }

        fn cmd(&mut self, command: PlaybackCmd) {
            let mut effects = Vec::new();
            self.playback.apply(command, self.now, &mut effects);
            self.record(effects);
        }

        fn done(&mut self, done: Done) {
            let mut effects = Vec::new();
            self.playback.done(done, self.now, &mut effects);
            self.record(effects);
        }

        fn audio(&mut self, fact: AudioFact) {
            let mut effects = Vec::new();
            self.playback.audio(fact, self.now, &mut effects);
            self.record(effects);
        }

        fn elapse(&mut self, duration: Duration) {
            self.now += duration;
        }

        fn view(&self) -> &PlaybackView {
            &self.playback.view
        }

        fn state(&self) -> PlaybackState {
            self.view().state.clone()
        }

        fn current(&self) -> Option<Uuid> {
            self.view().queue.current().map(|t| t.id)
        }

        /// The loads asked since last time, as (track, generation).
        fn loads(&mut self) -> Vec<(Uuid, u64)> {
            let jobs = std::mem::take(&mut self.jobs);
            jobs.iter()
                .filter_map(|job| match job {
                    Job::Load { track_id, generation, .. } => Some((*track_id, *generation)),
                    _ => None,
                })
                .collect()
        }

        fn plays_asked(&mut self) -> usize {
            let ops = std::mem::take(&mut self.ops);
            ops.iter().filter(|op| matches!(op, AudioOp::Play { .. })).count()
        }

        /// The server sends the track of load `generation`.
        fn load_arrives(&mut self, generation: u64) {
            self.done(Done::Loaded { generation, result: Ok(StreamBuffer::new()), lost: None });
        }

        /// The audio output has opened the track.
        fn started(&mut self) {
            assert_eq!(self.plays_asked(), 1, "una sola richiesta di Play");
            self.audio(AudioFact::Started(Ok(())));
        }

        /// `tracks` from `start`, loaded and started.
        fn play(&mut self, tracks: Vec<Track>, start: usize) {
            self.cmd(PlaybackCmd::Play { tracks: tracks.into(), start });
            let (_, generation) = self.loads().pop().expect("un caricamento");
            self.load_arrives(generation);
            self.started();
            assert!(self.view().is_playing(), "{:?}", self.state());
        }

        /// Fires the tick: the core asks for the audio's position and this answers.
        fn poll(&mut self, position: Duration, finished: bool) {
            let mut effects = Vec::new();
            self.playback.fire(Timer::Tick, self.now, &mut effects);
            self.record(effects);
            let polls = std::mem::take(&mut self.ops).iter().filter(|op| matches!(op, AudioOp::Poll)).count();
            assert_eq!(polls, 1, "un battito chiede una lettura");
            self.audio(AudioFact::Polled { position, finished, seek_failed: false, measured_auto_eq: None });
        }

        /// A tick every 250 ms up to `until`, with the audio advancing as the time does.
        fn listen_until(&mut self, from: Duration, until: Duration) {
            let mut at = from;
            while at < until {
                at += TICK;
                self.elapse(TICK);
                self.poll(at, false);
            }
        }

        fn library(&mut self) -> Vec<LibraryCmd> {
            self.playback.take_library()
        }
    }

    /// `tracks` from `start`, held: loaded and opened, but waiting.
    fn play_held(rig: &mut Rig, tracks: Vec<Track>, start: usize) {
        rig.cmd(PlaybackCmd::PlayHeld { tracks: tracks.into(), start });
        let (_, generation) = rig.loads().pop().expect("un caricamento");
        rig.load_arrives(generation);
    }

    fn held_flags(rig: &mut Rig) -> Vec<bool> {
        std::mem::take(&mut rig.ops)
            .iter()
            .filter_map(|op| match op {
                AudioOp::Play { hold, .. } => Some(*hold),
                _ => None,
            })
            .collect()
    }

    fn resumes(rig: &mut Rig) -> usize {
        std::mem::take(&mut rig.ops).iter().filter(|op| matches!(op, AudioOp::Resume)).count()
    }

    #[test]
    fn a_held_track_opens_silent_waits_paused_at_zero_and_plays_on_release() {
        let mut rig = Rig::new();
        play_held(&mut rig, vec![track(1, 200), track(2, 200)], 0);
        assert_eq!(held_flags(&mut rig), vec![true], "the audio is asked to open it held");
        rig.audio(AudioFact::Started(Ok(())));
        assert_eq!(rig.state(), PlaybackState::Paused);
        assert_eq!(rig.view().clock.at(rig.now), Duration::ZERO);
        assert_eq!(rig.view().started, rig.view().generation, "it counts as started");
        assert!(!rig.armed, "no tick for a track that does not play");

        rig.elapse(secs(3));
        assert_eq!(rig.view().clock.at(rig.now), Duration::ZERO, "held at 0:00, the clock does not run");

        rig.cmd(PlaybackCmd::Release);
        assert_eq!(rig.state(), PlaybackState::Playing);
        assert_eq!(resumes(&mut rig), 1);
        assert!(rig.armed);
        assert_eq!(rig.view().clock.at(rig.now), Duration::ZERO);

        rig.cmd(PlaybackCmd::Release);
        assert_eq!(resumes(&mut rig), 0, "a second release does nothing");
    }

    #[test]
    fn releasing_before_the_track_has_loaded_or_opened_plays_it_without_a_hold() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::PlayHeld { tracks: vec![track(1, 200)].into(), start: 0 });
        let (_, generation) = rig.loads().pop().unwrap();
        rig.cmd(PlaybackCmd::Release);
        rig.load_arrives(generation);
        assert_eq!(held_flags(&mut rig), vec![false], "released while loading: it opens playing");
        rig.audio(AudioFact::Started(Ok(())));
        assert_eq!(rig.state(), PlaybackState::Playing);

        // Released while the audio opens it held: a resume follows the open and the answer finds it playing.
        let mut rig = Rig::new();
        play_held(&mut rig, vec![track(1, 200)], 0);
        assert_eq!(held_flags(&mut rig), vec![true]);
        rig.cmd(PlaybackCmd::Release);
        assert_eq!(resumes(&mut rig), 1);
        rig.audio(AudioFact::Started(Ok(())));
        assert_eq!(rig.state(), PlaybackState::Playing);
    }

    #[test]
    fn toggling_or_starting_anything_else_frees_a_held_track() {
        let mut rig = Rig::new();
        play_held(&mut rig, vec![track(1, 200), track(2, 200)], 0);
        rig.audio(AudioFact::Started(Ok(())));
        held_flags(&mut rig);
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(rig.state(), PlaybackState::Playing);
        assert_eq!(resumes(&mut rig), 1);
        rig.cmd(PlaybackCmd::Release);
        assert_eq!(resumes(&mut rig), 0, "the toggle already freed it");

        let mut rig = Rig::new();
        play_held(&mut rig, vec![track(1, 200), track(2, 200)], 0);
        rig.audio(AudioFact::Started(Ok(())));
        held_flags(&mut rig);
        rig.cmd(PlaybackCmd::Next);
        let (_, generation) = rig.loads().pop().unwrap();
        rig.load_arrives(generation);
        assert_eq!(held_flags(&mut rig), vec![false], "the next track is not held");
        rig.audio(AudioFact::Started(Ok(())));
        assert_eq!(rig.state(), PlaybackState::Playing);

        let mut rig = Rig::new();
        play_held(&mut rig, vec![track(1, 200)], 0);
        rig.audio(AudioFact::Started(Ok(())));
        rig.cmd(PlaybackCmd::Release);
        assert_eq!(rig.state(), PlaybackState::Playing);
        let _ = std::mem::take(&mut rig.ops);
        rig.cmd(PlaybackCmd::Release);
        assert!(rig.ops.is_empty());
    }

    #[test]
    fn a_track_marked_to_stop_after_ends_in_silence_and_a_new_load_cancels_it() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 200), track(2, 200)], 0);
        rig.cmd(PlaybackCmd::StopAfter(Some(id(1))));
        rig.elapse(secs(200));
        rig.poll(secs(200), true);
        assert_eq!(rig.state(), PlaybackState::Stopped, "no next track starts");
        assert!(rig.loads().is_empty());

        // A load that starts after the mark cancels it: track 2 ends as usual, into track 3.
        let mut rig = Rig::new();
        rig.play(vec![track(1, 200), track(2, 200), track(3, 200)], 0);
        rig.cmd(PlaybackCmd::StopAfter(Some(id(2))));
        rig.cmd(PlaybackCmd::Next);
        let (_, generation) = rig.loads().pop().unwrap();
        rig.load_arrives(generation);
        rig.started();
        rig.elapse(secs(200));
        rig.poll(secs(200), true);
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(3) });
    }

    #[test]
    fn a_song_counts_after_thirty_seconds_or_half_when_short() {
        let long = secs(240);
        assert!(!heard_enough(secs(29), long));
        assert!(heard_enough(secs(30), long));
        let clip = secs(20);
        assert!(!heard_enough(secs(9), clip));
        assert!(heard_enough(secs(10), clip));
    }

    #[test]
    fn the_sleep_timers_expire_as_they_should() {
        let start = Instant::now();
        let timer = SleepTimer::new(SleepChoice::Minutes(15), start);
        assert!(!timer.expired(start + secs(14 * 60)));
        assert!(timer.expired(start + secs(15 * 60)));
        assert_eq!(timer.remaining_label(start), "15 min");
        assert_eq!(timer.remaining_label(start + secs(15 * 60 - 20)), "20 s");
        let end = SleepTimer::new(SleepChoice::EndOfTrack, start);
        assert!(!end.expired(start + secs(3600)));
        assert_eq!(end.remaining_label(start), "fine brano");
    }

    #[test]
    fn an_idle_domain_asks_for_nothing_and_arms_no_timer() {
        let mut rig = Rig::new();
        assert!(!rig.armed);
        rig.cmd(PlaybackCmd::Toggle);
        assert!(rig.loads().is_empty(), "nothing in the queue: nothing to load");
        assert_eq!(rig.state(), PlaybackState::Stopped);
        assert!(!rig.armed && rig.arms == 0);
    }

    #[test]
    fn a_stale_audio_generation_is_ignored() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 4), track(2, 4)].into(), start: 0 });
        let first = rig.loads()[0].1;
        rig.cmd(PlaybackCmd::Next);
        let second = rig.loads()[0].1;
        assert_eq!(second, first + 1, "ogni caricamento ha la sua generazione");
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) });

        // The replies of the superseded load, good or bad, arrive late and change nothing.
        rig.load_arrives(first);
        rig.done(Done::Loaded { generation: first, result: Err(AppError::Network), lost: None });
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) });
        assert_eq!(rig.plays_asked(), 0);
        assert!(rig.library().is_empty(), "nessun ascolto registrato");

        rig.load_arrives(second);
        rig.started();
        assert_eq!(rig.state(), PlaybackState::Playing);
        assert!(matches!(rig.library().as_slice(), [LibraryCmd::RememberListen(t)] if t.id == id(2)));
    }

    #[test]
    fn play_from_stopped_loads_the_current_track() {
        let mut rig = Rig::new();
        // The queue resumed from the last session, stopped on the second track.
        let mut config = CoreConfig::default();
        Arc::make_mut(&mut config.queue).replace(vec![track(1, 4), track(2, 4)], 1, 7);
        rig.playback = Playback::new(config.playback(), None, 7, 1_000);
        assert_eq!(rig.state(), PlaybackState::Stopped);

        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) }, "parte il brano corrente");
        assert_eq!(rig.loads(), [(id(2), 1)]);
        assert_eq!(rig.view().queue.position(), Some(1));
        assert_eq!(rig.view().clock.at(rig.now), Duration::ZERO);

        // Play during the loading does nothing.
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!((rig.state(), rig.view().generation), (PlaybackState::Loading { track_id: id(2) }, 1));
        assert!(rig.loads().is_empty());

        // After an error, Play retries the same track with a new load.
        for _ in 0..LOAD_RETRY_WAITS.len() {
            load_fails(&mut rig, AppError::Network);
            fire_retry(&mut rig);
        }
        rig.jobs.clear();
        load_fails(&mut rig, AppError::Network);
        assert_eq!(rig.state(), PlaybackState::Error(AppError::Network.to_string()));
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!((rig.state(), rig.view().generation), (PlaybackState::Loading { track_id: id(2) }, 2));
        assert_eq!(rig.loads(), [(id(2), 2)]);
    }

    /// The domain of a core started again from `fields`.
    fn restarted(fields: PlaybackFields) -> Rig {
        Rig { playback: Playback::new(fields, None, 7, 1_000), ..Rig::new() }
    }

    #[test]
    fn a_paused_entry_is_saved_with_its_position_and_resumes_there_after_a_restart() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60), track(2, 60)], 0);
        rig.listen_until(Duration::ZERO, secs(20));
        assert!(rig.playback.take_persist(), "starting a track saves");
        rig.cmd(PlaybackCmd::Toggle);
        assert!(rig.playback.take_persist(), "a pause saves where it is");
        let fields = rig.playback.fields(rig.now);
        assert_eq!(fields.position_ms, 20_000);

        let mut rig = restarted(fields);
        assert_eq!((rig.state(), rig.current()), (PlaybackState::Stopped, Some(id(1))));
        assert_eq!(rig.view().clock.position, secs(20), "the stopped entry shows where it resumes");
        assert_eq!(rig.playback.fields(rig.now).position_ms, 20_000, "a save before play keeps it");
        rig.cmd(PlaybackCmd::Toggle);
        let (_, generation) = rig.loads().pop().expect("a load");
        assert_eq!(rig.playback.fields(rig.now).position_ms, 20_000, "and so does a save while it loads");
        rig.load_arrives(generation);
        rig.started();
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Seek(at) if *at == secs(20))), "{:?}", rig.ops);
        assert_eq!((rig.state(), rig.view().clock.at(rig.now)), (PlaybackState::Playing, secs(20)));
    }

    #[test]
    fn shutting_down_keeps_the_position_of_the_playing_entry() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60)], 0);
        rig.listen_until(Duration::ZERO, secs(7));
        let mut effects = Vec::new();
        rig.playback.close(rig.now, &mut effects);
        assert_eq!(rig.state(), PlaybackState::Stopped);
        assert!(rig.playback.take_persist());
        assert_eq!(rig.playback.fields(rig.now).position_ms, 7_000);
    }

    #[test]
    fn starting_anything_else_forgets_the_resume_point() {
        let mut fields = CoreConfig::default().playback();
        let mut queue = Queue::default();
        queue.replace(vec![track(1, 60), track(2, 60)], 0, 3);
        fields.queue = Arc::new(queue);
        fields.position_ms = 30_000;
        let mut rig = restarted(fields);
        rig.cmd(PlaybackCmd::PlayAt(1));
        let (_, generation) = rig.loads().pop().expect("a load");
        rig.load_arrives(generation);
        rig.started();
        assert!(!rig.ops.iter().any(|op| matches!(op, AudioOp::Seek(_))), "{:?}", rig.ops);
        rig.cmd(PlaybackCmd::PlayAt(0));
        assert_eq!(rig.playback.fields(rig.now).position_ms, 0, "the first entry starts again from zero");
    }

    #[test]
    fn nothing_to_resume_without_a_current_entry() {
        let mut fields = CoreConfig::default().playback();
        fields.position_ms = 30_000;
        let rig = restarted(fields);
        assert_eq!(rig.view().clock.position, Duration::ZERO);
        assert_eq!(rig.playback.fields(rig.now).position_ms, 0);
    }

    #[test]
    fn pause_then_resume_keeps_the_position() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 4)], 0);
        let generation = rig.view().generation;
        rig.listen_until(Duration::ZERO, secs(1));
        assert_eq!(rig.view().clock.at(rig.now), secs(1));

        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(rig.state(), PlaybackState::Paused);
        assert!(!rig.armed, "in pausa il core non si sveglia");
        // The output says where it really is: the pause re-anchors the clock there.
        rig.audio(AudioFact::Position(millis(1_040)));
        rig.elapse(secs(5));
        assert_eq!(rig.view().clock.at(rig.now), millis(1_040), "in pausa la posizione non avanza");

        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(rig.state(), PlaybackState::Playing);
        assert!(rig.armed);
        rig.elapse(secs(1));
        assert_eq!(rig.view().clock.at(rig.now), millis(2_040), "si riprende da dov'era");
        assert_eq!(rig.view().generation, generation, "pausa e ripresa non ricaricano il brano");
        assert!(rig.loads().is_empty());
    }

    #[test]
    fn no_device_reports_the_device_error() {
        // Without a sound card the host answers each Play this way (`run_audio` without an output).
        let mut none = None;
        let fact = run_audio(
            &mut none,
            AudioOp::Play {
                stream: StreamBuffer::new(),
                volume: 1.0,
                hold: false,
                track_id: Uuid::nil(),
                cached_auto_eq: None,
            },
        );
        let Some(AudioFact::Started(Err(AppError::AudioDevice))) = fact else { panic!("{fact:?}") };

        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 4)].into(), start: 0 });
        let generation = rig.loads()[0].1;
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Err(AppError::AudioDevice)));
        assert_eq!(rig.state(), PlaybackState::Error(AppError::AudioDevice.to_string()));
        assert!(rig.library().is_empty(), "un brano che non suona non è un ascolto");
        assert!(!rig.armed, "in errore il battito non gira: niente tempo ascoltato");
    }

    /// The current load, answered with `err`.
    fn load_fails(rig: &mut Rig, err: AppError) {
        let generation = rig.view().generation;
        rig.done(Done::Loaded { generation, result: Err(err), lost: None });
    }

    fn server_error() -> AppError {
        AppError::Api { status: 503, code: "unavailable".into(), message: "giù".into() }
    }

    fn fire_retry(rig: &mut Rig) {
        let mut effects = Vec::new();
        rig.playback.fire(Timer::RetryLoad, rig.now, &mut effects);
        rig.record(effects);
    }

    fn qualities(rig: &mut Rig) -> Vec<Quality> {
        std::mem::take(&mut rig.jobs)
            .iter()
            .filter_map(|job| match job {
                Job::Load { quality, .. } => Some(*quality),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_passing_failure_is_tried_again_before_anything_else() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200)].into(), start: 0 });
        rig.jobs.clear();
        rig.retry_loads.clear();
        load_fails(&mut rig, AppError::Network);
        assert_eq!(rig.retry_loads, [Some(LOAD_RETRY_WAITS[0])]);
        assert!(matches!(rig.state(), PlaybackState::Loading { .. }), "still opening, no error shown");
        fire_retry(&mut rig);
        assert_eq!(qualities(&mut rig), [Quality::Lossless]);
        load_fails(&mut rig, AppError::Timeout);
        fire_retry(&mut rig);
        rig.jobs.clear();
        // With no network the queue does not run away: the player says why and waits.
        load_fails(&mut rig, AppError::Network);
        assert_eq!(rig.state(), PlaybackState::Error(AppError::Network.to_string()));
        assert!(rig.jobs.is_empty() && rig.playback.take_heal().is_empty());
    }

    #[test]
    fn a_track_that_does_not_open_tries_the_other_quality_then_the_catalogue_then_the_next_one() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200), track(2, 200)].into(), start: 0 });
        rig.jobs.clear();
        load_fails(&mut rig, AppError::AudioDecode);
        assert_eq!(qualities(&mut rig), [Quality::Standard], "the other version of the same track");
        load_fails(&mut rig, AppError::AudioDecode);
        assert_eq!(rig.playback.take_heal().len(), 1, "then the same song in the catalogue");
        assert!(matches!(rig.state(), PlaybackState::Loading { .. }));
        rig.cmd(PlaybackCmd::HealFailed(id(1)));
        assert_eq!(rig.current(), Some(id(2)), "one broken track does not stop the music");
        assert_eq!(qualities(&mut rig), [Quality::Lossless], "the next one starts in the chosen quality");
        let event = rig.view().event.clone().expect("announced").event;
        assert!(matches!(event, PlaybackEvent::Skipped(track) if track.id == id(1)));
    }

    #[test]
    fn audio_the_output_cannot_decode_takes_the_same_way() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200)].into(), start: 0 });
        let (_, generation) = rig.loads().pop().unwrap();
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Err(AppError::AudioDecode)));
        assert_eq!(qualities(&mut rig), [Quality::Standard]);
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Ok(())));
        assert!(rig.view().is_playing());
        // The sound output missing is not the track's fault.
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200), track(2, 200)].into(), start: 0 });
        let (_, generation) = rig.loads().pop().unwrap();
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Err(AppError::AudioDevice)));
        assert_eq!(rig.state(), PlaybackState::Error(AppError::AudioDevice.to_string()));
        assert_eq!(rig.current(), Some(id(1)));
    }

    #[test]
    fn a_server_with_nothing_that_plays_stops_the_queue_instead_of_running_through_it() {
        let mut rig = Rig::new();
        let tracks: Vec<Track> = (1..=12).map(|n| track(n, 200)).collect();
        rig.cmd(PlaybackCmd::Play { tracks: tracks.into(), start: 0 });
        for _ in 0..12 {
            for _ in 0..LOAD_RETRY_WAITS.len() {
                load_fails(&mut rig, server_error());
                fire_retry(&mut rig);
            }
            load_fails(&mut rig, server_error());
            load_fails(&mut rig, server_error());
            let Some(lost) = rig.playback.take_heal().pop() else { break };
            rig.cmd(PlaybackCmd::HealFailed(lost.id));
            if matches!(rig.state(), PlaybackState::Error(_)) {
                break;
            }
        }
        assert!(matches!(rig.state(), PlaybackState::Error(_)));
        assert_eq!(rig.current(), Some(id(1 + u128::from(MAX_SKIPS_IN_A_ROW))));
    }

    #[test]
    fn a_track_cut_off_by_the_network_resumes_where_it_was() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200), track(2, 200)].into(), start: 0 });
        let (_, generation) = rig.loads().pop().unwrap();
        let stream = StreamBuffer::new();
        rig.done(Done::Loaded { generation, result: Ok(stream.clone()), lost: None });
        rig.started();
        stream.fail();
        rig.elapse(secs(60));
        rig.poll(secs(60), true);
        assert_eq!(rig.current(), Some(id(1)), "not the next track");
        let (again, generation) = rig.loads().pop().expect("opened again");
        assert_eq!(again, id(1));
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Ok(())));
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Seek(at) if *at == secs(60))));

        // At its real end it is over, whatever the download did.
        rig.ops.clear();
        rig.elapse(secs(138));
        rig.poll(secs(198), true);
        assert_eq!(rig.current(), Some(id(2)));
    }

    #[test]
    fn a_missing_track_is_healed() {
        let not_found =
            || AppError::Api { status: 404, code: "not_found".into(), message: "Brano non trovato".into() };
        let mut rig = Rig::new();
        let missing = track(1, 4);
        rig.cmd(PlaybackCmd::Play { tracks: vec![missing.clone(), track(2, 4)].into(), start: 0 });
        let generation = rig.loads()[0].1;

        // The server no longer has the track: it asks the catalog (the store of the passing between
        // domains), and meanwhile it stays loading, without error.
        rig.done(Done::Loaded { generation, result: Err(not_found()), lost: None });
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(1) });
        let wanted = rig.playback.take_heal();
        assert_eq!(wanted.iter().map(|t| t.id).collect::<Vec<_>>(), [missing.id]);
        assert!(rig.playback.take_heal().is_empty(), "il serbatoio si svuota");

        // Found again with another identifier: it takes its place in the queue, and starts.
        let found = track(9, 4);
        rig.cmd(PlaybackCmd::ReplaceTrack { old: missing.id, new: Box::new(found.clone()), restart: true });
        assert_eq!(rig.current(), Some(found.id));
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: found.id });
        assert_eq!(rig.view().generation, generation + 1);

        // A track that is not found again stays in error, and it is searched for only once per session.
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![missing.clone()].into(), start: 0 });
        let generation = rig.loads()[0].1;
        rig.done(Done::Loaded { generation, result: Err(not_found()), lost: None });
        assert_eq!(rig.playback.take_heal().len(), 1);
        rig.cmd(PlaybackCmd::HealFailed(missing.id));
        assert_eq!(
            rig.state(),
            PlaybackState::Error(
                "Questo brano non è più disponibile sul server e non l'ho ritrovato nel catalogo.".into()
            )
        );
        rig.cmd(PlaybackCmd::Toggle);
        let generation = rig.loads()[0].1;
        rig.done(Done::Loaded { generation, result: Err(not_found()), lost: None });
        assert_eq!(rig.state(), PlaybackState::Error(not_found().to_string()));
        assert!(rig.playback.take_heal().is_empty(), "la seconda volta non si cerca di nuovo");
    }

    #[test]
    fn replacing_a_track_changes_nothing_when_the_queue_does_not_hold_it() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 4)], 0);
        let before = Arc::clone(&rig.playback.view);
        rig.cmd(PlaybackCmd::ReplaceTrack { old: id(5), new: Box::new(track(6, 4)), restart: true });
        rig.cmd(PlaybackCmd::PatchCovers(Arc::new(HashMap::from([(id(5), Some("x".to_owned()))]))));
        assert!(Arc::ptr_eq(&before, &rig.playback.view));
    }

    #[test]
    fn previous_after_three_seconds_restarts() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 8), track(2, 8)], 1);
        rig.elapse(millis(3_500));
        let generation = rig.view().generation;

        // Beyond three seconds, "previous" restarts from the beginning, on the same track and without reloading it.
        rig.cmd(PlaybackCmd::Previous);
        assert_eq!(rig.view().queue.position(), Some(1));
        assert_eq!(rig.view().clock.at(rig.now), Duration::ZERO);
        assert_eq!(rig.state(), PlaybackState::Playing);
        assert_eq!(rig.view().generation, generation);
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Seek(at) if *at == Duration::ZERO)));
        assert_eq!(rig.view().seeks, 1, "il riparti da capo è uno spostamento");

        // Within three seconds it goes to the previous track.
        rig.elapse(secs(1));
        rig.cmd(PlaybackCmd::Previous);
        assert_eq!(rig.view().queue.position(), Some(0));
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(1) });
        assert_eq!(rig.view().generation, generation + 1);
    }

    #[test]
    fn a_cached_or_warm_buffer_skips_the_network() {
        let mut rig = Rig::new();
        let quality = rig.view().quality;
        rig.play(vec![track(1, 4), track(2, 4)], 0);
        // Starting, the core prepares the head of the next track.
        assert!(
            rig.jobs
                .iter()
                .any(|job| matches!(job, Job::Warm { track_id, whole: false, .. } if *track_id == id(2))),
            "{:?}",
            rig.jobs
        );
        rig.jobs.clear();

        // The track just played is listened to again from its buffer: no request, the audio starts again.
        rig.cmd(PlaybackCmd::PlayAt(0));
        assert!(rig.loads().is_empty());
        rig.started();
        assert!(rig.view().is_playing());

        // A track prepared in advance starts from its warm head, which leaves the cache.
        rig.done(Done::Warmed { track_id: id(2), quality, result: Ok(StreamBuffer::new()) });
        assert!(!rig.playback.warm.wants(id(2), quality), "la testata è pronta");
        rig.cmd(PlaybackCmd::Next);
        assert!(rig.loads().is_empty());
        rig.started();
        assert!(rig.playback.warm.wants(id(2), quality), "chi suona il buffer lo toglie dalla cache");
    }

    #[test]
    fn the_next_track_is_released_or_fetched_whole_in_the_last_seconds() {
        // The next one's head is warm and idle: in the last seconds it is left to download.
        let mut rig = Rig::new();
        let quality = rig.view().quality;
        rig.play(vec![track(1, 60), track(2, 60)], 0);
        let head = StreamBuffer::new();
        head.hold_at(0);
        assert!(head.is_held());
        rig.done(Done::Warmed { track_id: id(2), quality, result: Ok(head.clone()) });
        rig.jobs.clear();
        rig.listen_until(Duration::ZERO, secs(34));
        assert!(head.is_held(), "troppo presto");
        rig.listen_until(secs(34), secs(36));
        assert!(!head.is_held(), "negli ultimi 25 secondi il download continua");
        assert!(!rig.jobs.iter().any(|job| matches!(job, Job::Warm { .. })), "{:?}", rig.jobs);

        // If the head is not there (the opening failed), the whole track is asked for, once only.
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60), track(2, 60)], 0);
        rig.done(Done::Warmed { track_id: id(2), quality, result: Err(AppError::Network) });
        rig.jobs.clear();
        rig.listen_until(Duration::ZERO, secs(34));
        assert!(rig.jobs.is_empty(), "troppo presto");
        rig.listen_until(secs(34), secs(40));
        let whole = rig.jobs.iter().filter(|job| matches!(job, Job::Warm { whole: true, .. })).count();
        assert_eq!(whole, 1, "{:?}", rig.jobs);
    }

    #[test]
    fn a_finished_track_advances() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1), track(2, 1)], 0);
        rig.listen_until(Duration::ZERO, millis(750));
        let generation = rig.view().generation;
        rig.library();

        rig.elapse(TICK);
        rig.poll(secs(1), true);
        assert_eq!(rig.view().queue.position(), Some(1));
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) });
        assert_eq!(rig.view().generation, generation + 1);
        // The listened time up to the previous tick reaches the library when the track changes.
        assert!(matches!(rig.library().as_slice(), [LibraryCmd::Listen(750)]));
        assert!(!rig.armed, "in caricamento il core non si sveglia");
    }

    #[test]
    fn repeat_one_replays() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1), track(2, 1)], 0);
        rig.cmd(PlaybackCmd::CycleRepeat);
        rig.cmd(PlaybackCmd::CycleRepeat);
        assert_eq!(rig.view().queue.repeat(), Repeat::One);
        let generation = rig.view().generation;

        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.view().queue.position(), Some(0), "resta sullo stesso brano");
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(1) }, "o meglio, riparte");
        // The same track starts again from the buffer in memory, with no network: the Play is already asked.
        assert!(rig.loads().is_empty());
        rig.started();
        assert_eq!(rig.state(), PlaybackState::Playing);
        assert_eq!(rig.view().generation, generation + 1);
        rig.elapse(millis(500));
        assert_eq!(rig.view().clock.at(rig.now), millis(500), "ricomincia da capo");
    }

    /// An artist page with these tracks, as the server answers the request of automatic playback.
    fn autoplay_page(tracks: Vec<Track>) -> Box<ArtistPage> {
        Box::new(ArtistPage {
            id: Uuid::from_u128(1001),
            name: String::new(),
            image_url: None,
            albums: Vec::new(),
            tracks,
        })
    }

    /// The automatic-playback requests asked since last time, as (artist, ticket).
    fn autoplay_asks(rig: &mut Rig) -> Vec<(Uuid, u64)> {
        let jobs = std::mem::take(&mut rig.jobs);
        jobs.into_iter()
            .filter_map(|job| match job {
                Job::Autoplay { artist, ticket, .. } => Some((artist, ticket)),
                _ => None,
            })
            .collect()
    }

    fn answer(rig: &mut Rig, ticket: u64, tracks: Vec<Track>) {
        rig.done(Done::Autoplay { ticket, result: Ok(autoplay_page(tracks)) });
    }

    fn queued(rig: &Rig) -> Vec<Uuid> {
        rig.view().queue.entries().map(|(_, t)| t.id).collect()
    }

    /// A single track that is played asks for what follows at once, and playing it is not interrupted: the
    /// queue fills ahead, so «Prossimo» has tracks while it is still playing.
    #[test]
    fn a_single_track_fills_the_queue_ahead_without_stopping() {
        let mut rig = Rig::new();
        assert!(rig.view().autoplay, "la riproduzione automatica è accesa di default");
        rig.play(vec![track(1, 60)], 0);
        let asks = autoplay_asks(&mut rig);
        assert_eq!(asks.len(), 1, "una sola richiesta: {asks:?}");
        assert_eq!(asks[0].0, track(1, 60).artist.id, "dall'artista dell'ultimo brano");
        assert!(rig.view().is_playing(), "il brano continua mentre i prossimi arrivano");

        answer(&mut rig, asks[0].1, (2..=20).map(|n| track(n, 60)).collect());
        assert_eq!(rig.view().queue.len(), 1 + AUTOPLAY_COUNT, "dieci brani in coda");
        assert_eq!(rig.current(), Some(id(1)));
        assert!(rig.view().is_playing());
        assert!(rig.view().event.is_none(), "riempire in anticipo non avvisa nessuno");
        // With the queue full the tick asks for nothing more.
        rig.elapse(TICK);
        rig.poll(millis(250), false);
        assert!(autoplay_asks(&mut rig).is_empty());
    }

    /// The queue looks almost over while the songs of a list are on their way: automatic playback waits for them.
    #[test]
    fn autoplay_adds_nothing_while_the_listeners_list_is_coming() {
        let mut rig = Rig::new();
        rig.playback.set_more_coming(true);
        rig.play(vec![track(1, 60)], 0);
        assert!(autoplay_asks(&mut rig).is_empty());
        rig.playback.set_more_coming(false);
        rig.elapse(TICK);
        rig.poll(millis(250), false);
        assert_eq!(autoplay_asks(&mut rig).len(), 1, "the list is all there");
    }

    /// The end of the track moves on to the tracks that were already queued, with no wait and no network.
    #[test]
    fn at_the_end_the_next_autoplay_track_starts() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        answer(&mut rig, ticket, vec![track(4, 1), track(7, 1)]);
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        let next = rig.current();
        assert!(next == Some(id(4)) || next == Some(id(7)), "{next:?}");
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: next.unwrap_or_default() });
        assert_eq!(rig.view().queue.repeat(), Repeat::Off);
    }

    /// The track ends while the request is still on its way: the music waits, and the answer carries it on.
    #[test]
    fn a_track_ending_before_the_answer_waits_for_it() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(1) }, "l'audio è finito");
        assert!(!rig.armed, "il battito non gira più: nessuna seconda richiesta");
        assert!(autoplay_asks(&mut rig).is_empty());

        answer(&mut rig, ticket, vec![track(4, 1), track(7, 1)]);
        assert_eq!(rig.view().queue.len(), 3);
        assert_eq!(rig.view().queue.position(), Some(1));
        assert!(matches!(&rig.view().event, Some(Raised { event: PlaybackEvent::AutoplayAdded, .. })));
    }

    /// With the network down and nothing on the device the music stops, and the tick does not ask again.
    #[test]
    fn a_failed_request_stops_at_the_end_and_is_not_repeated() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        rig.done(Done::Autoplay { ticket, result: Err(AppError::Network) });
        assert!(rig.view().is_playing(), "un errore in anticipo non ferma il brano");
        rig.elapse(TICK);
        rig.poll(millis(250), false);
        assert!(autoplay_asks(&mut rig).is_empty(), "un tentativo per brano, non a ogni battito");

        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.state(), PlaybackState::Stopped);
        assert!(rig.playback.autoplay_ask.is_none());
        assert!(autoplay_asks(&mut rig).is_empty());
    }

    /// Offline: the tracks downloaded to the device stand in for the radio.
    #[test]
    fn offline_autoplay_falls_back_to_the_downloaded_tracks() {
        let mut rig = Rig::new();
        let file = local_file(8);
        rig.playback.set_local(&local_map(&[(1, &file), (5, &file), (6, &file)]));
        let saved = |n: u128| SavedTrack {
            track: track(n, 1),
            path: file.path.clone(),
            format: "flac".into(),
            quality: None,
            size: file.size,
            sha256: String::new(),
        };
        rig.playback.set_saved(&vec![saved(1), saved(5), saved(6), saved(9)].into());
        rig.play(vec![track(1, 1)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        rig.done(Done::Autoplay { ticket, result: Err(AppError::Network) });
        let mut ids = queued(&rig);
        ids.sort();
        // 9 is in the index but not on disk (lost), and 1 is the track itself.
        assert_eq!(ids, vec![id(1), id(5), id(6)]);
        assert!(rig.view().is_playing());
    }

    /// A server that answers with nothing new, or with an error, does not bring the downloaded songs in.
    #[test]
    fn an_answering_server_never_gets_the_downloads_instead() {
        let busy = AppError::Api { status: 429, code: "rate_limited".into(), message: "occupato".into() };
        for result in [Ok(autoplay_page(Vec::new())), Err(busy)] {
            let mut rig = Rig::new();
            let file = local_file(8);
            rig.playback.set_local(&local_map(&[(5, &file)]));
            rig.playback.set_saved(
                &vec![SavedTrack {
                    track: track(5, 1),
                    path: file.path.clone(),
                    format: "flac".into(),
                    quality: None,
                    size: file.size,
                    sha256: String::new(),
                }]
                .into(),
            );
            rig.play(vec![track(1, 1)], 0);
            let ticket = autoplay_asks(&mut rig)[0].1;
            rig.done(Done::Autoplay { ticket, result });
            assert_eq!(queued(&rig), vec![id(1)]);
        }
    }

    /// The artist has nothing else: other artists' recent releases fill in, and nothing is queued twice.
    #[test]
    fn autoplay_uses_the_catalogue_and_never_queues_a_track_twice() {
        let mut rig = Rig::new();
        let pool: Arc<[Track]> = vec![track(4, 1), track(5, 1)].into();
        rig.playback.set_pool(Some(&pool));
        rig.play(vec![track(1, 1), track(2, 1)], 1);
        let ticket = autoplay_asks(&mut rig)[0].1;
        // The page lists the queued tracks again, and a track twice.
        answer(&mut rig, ticket, vec![track(1, 1), track(2, 1), track(3, 1), track(3, 1)]);
        let ids = queued(&rig);
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "senza doppioni: {ids:?}");
        // The last queued track is 2 (artist 1002): 3 comes from its page, 4 from the catalogue, and 5, the same
        // artist's release in the catalogue, stays out.
        assert!(ids.contains(&id(3)) && ids.contains(&id(4)));
        assert!(!ids.contains(&id(5)), "le uscite dello stesso artista restano fuori");
    }

    /// What was played a moment ago is not offered again, even once it has left the queue.
    #[test]
    fn autoplay_skips_the_recently_played() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(2, 1)].into(), start: 0 });
        let (_, generation) = rig.loads().pop().unwrap_or_default();
        rig.load_arrives(generation);
        rig.started();
        let ticket = autoplay_asks(&mut rig).pop().map(|(_, t)| t).unwrap_or_default();
        // Track 1 was played before the queue was replaced: it is recent.
        answer(&mut rig, ticket, vec![track(1, 1), track(3, 1)]);
        assert_eq!(queued(&rig), vec![id(2), id(3)]);
    }

    /// The queue is topped up only when two tracks or fewer are left.
    #[test]
    fn the_queue_is_topped_up_when_two_tracks_are_left() {
        let mut rig = Rig::new();
        rig.play((1..=6).map(|n| track(n, 60)).collect(), 0);
        assert!(autoplay_asks(&mut rig).is_empty(), "cinque brani davanti: niente da chiedere");
        rig.cmd(PlaybackCmd::PlayAt(2));
        let (_, generation) = rig.loads().pop().unwrap_or_default();
        rig.load_arrives(generation);
        rig.started();
        assert!(autoplay_asks(&mut rig).is_empty(), "tre brani davanti");
        rig.cmd(PlaybackCmd::PlayAt(3));
        let (_, generation) = rig.loads().pop().unwrap_or_default();
        rig.load_arrives(generation);
        rig.started();
        assert_eq!(autoplay_asks(&mut rig).len(), 1, "ne restano due: si chiede");
    }

    /// Repeat one loops because the listener chose it, and then automatic playback stays out of the way.
    #[test]
    fn repeat_one_loops_only_when_chosen() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        rig.jobs.clear();
        rig.cmd(PlaybackCmd::CycleRepeat);
        rig.cmd(PlaybackCmd::CycleRepeat);
        assert_eq!(rig.view().queue.repeat(), Repeat::One);
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.current(), Some(id(1)), "ripete il brano scelto");
        assert!(autoplay_asks(&mut rig).is_empty(), "con ripeti uno la riproduzione automatica tace");

        // Not chosen (the default): the same track ending does not repeat.
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        answer(&mut rig, ticket, vec![track(4, 1)]);
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.current(), Some(id(4)));
    }

    /// A repeat mode left on by an earlier run is not restored, and «repeat all» does not make a lone track loop.
    #[test]
    fn a_stale_repeat_does_not_loop_a_single_track() {
        let mut fields = CoreConfig::default().playback();
        Arc::make_mut(&mut fields.queue).set_repeat(Repeat::All);
        let mut rig = Rig::new();
        rig.playback = Playback::new(fields, None, 7, 1_000);
        assert_eq!(rig.view().queue.repeat(), Repeat::Off, "il repeat non si ripristina dal disco");

        // Chosen in this session, then a single track is played: it plays on into automatic playback.
        rig.cmd(PlaybackCmd::CycleRepeat);
        assert_eq!(rig.view().queue.repeat(), Repeat::All);
        rig.play(vec![track(1, 1)], 0);
        assert_eq!(rig.view().queue.repeat(), Repeat::Off);
        let ticket = autoplay_asks(&mut rig)[0].1;
        answer(&mut rig, ticket, vec![track(4, 1)]);
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.current(), Some(id(4)));

        // «Repeat all» on a real list still wraps around it.
        rig.cmd(PlaybackCmd::CycleRepeat);
        rig.play(vec![track(1, 1), track(2, 1)], 1);
        assert_eq!(rig.view().queue.repeat(), Repeat::All);
        assert!(autoplay_asks(&mut rig).is_empty());
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.current(), Some(id(1)));
    }

    /// «Successivo» on the last track goes on with automatic playback too.
    #[test]
    fn next_on_the_last_track_goes_on_with_autoplay() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        rig.done(Done::Autoplay { ticket, result: Err(AppError::Network) });
        rig.cmd(PlaybackCmd::Next);
        assert_eq!(rig.state(), PlaybackState::Stopped, "niente in rete e niente sul dispositivo");

        let mut rig = Rig::new();
        let pool: Arc<[Track]> = vec![track(5, 60)].into();
        rig.playback.set_pool(Some(&pool));
        rig.play(vec![track(1, 60)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        // The request is still on its way when «Successivo» is pressed: the answer carries on.
        rig.cmd(PlaybackCmd::Next);
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(1) });
        answer(&mut rig, ticket, vec![track(4, 60)]);
        assert!(rig.current() == Some(id(4)) || rig.current() == Some(id(5)));
    }

    #[test]
    fn autoplay_ignores_a_stale_answer_and_stays_out_of_a_jam() {
        // Another choice is made while the tracks arrive: the late reply does nothing.
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1)], 0);
        let ticket = autoplay_asks(&mut rig)[0].1;
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(8, 5)].into(), start: 0 });
        let state = rig.state();
        answer(&mut rig, ticket, vec![track(4, 1)]);
        assert_eq!((rig.state(), rig.view().queue.len()), (state, 1));

        // In a jam the queue belongs to the group: autoplay asks for nothing.
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Group(true));
        rig.play(vec![track(1, 1)], 0);
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert!(autoplay_asks(&mut rig).is_empty());
        assert_eq!(rig.state(), PlaybackState::Stopped);

        // And it can be turned off in the settings: the music stops at the end.
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Autoplay(false));
        rig.play(vec![track(1, 1)], 0);
        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert!(autoplay_asks(&mut rig).is_empty());
        assert_eq!(rig.state(), PlaybackState::Stopped);
    }

    #[test]
    fn sleep_at_end_of_track_holds_the_next() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 1), track(2, 1)], 0);
        rig.cmd(PlaybackCmd::Sleep(Some(SleepChoice::EndOfTrack)));
        let generation = rig.view().generation;

        rig.elapse(secs(1));
        rig.poll(secs(1), true);
        assert_eq!(rig.state(), PlaybackState::Stopped);
        assert_eq!(rig.view().queue.position(), Some(1), "il prossimo brano è pronto in coda, ma non parte");
        assert_eq!(rig.view().generation, generation);
        assert!(rig.view().sleep.is_none(), "il timer si consuma");
        assert!(matches!(&rig.view().event, Some(Raised { event: PlaybackEvent::SleepStopped, .. })));

        // Play restarts from the next track.
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) });
    }

    #[test]
    fn a_minute_timer_pauses_when_it_expires_and_not_after_a_long_pause() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 600)], 0);
        rig.cmd(PlaybackCmd::Sleep(Some(SleepChoice::Minutes(5))));
        rig.listen_until(Duration::ZERO, secs(299));
        assert!(rig.view().is_playing());
        rig.listen_until(secs(299), secs(300));
        assert_eq!(rig.state(), PlaybackState::Paused);
        assert!(rig.view().sleep.is_none());
        assert!(matches!(&rig.view().event, Some(Raised { event: PlaybackEvent::SleepStopped, .. })));

        // A timer expired while the music was stopped must not stop it at the resume.
        let mut rig = Rig::new();
        rig.play(vec![track(1, 600)], 0);
        rig.cmd(PlaybackCmd::Sleep(Some(SleepChoice::Minutes(5))));
        rig.cmd(PlaybackCmd::Toggle);
        rig.elapse(secs(600));
        rig.cmd(PlaybackCmd::Toggle);
        assert!(rig.view().sleep.is_none(), "il timer scaduto in pausa si butta");
        rig.elapse(TICK);
        rig.poll(millis(250), false);
        assert!(rig.view().is_playing());
    }

    #[test]
    fn a_play_counts_after_thirty_seconds_or_half() {
        // A four-second track counts halfway, at the system time that belongs to it.
        let mut rig = Rig::new();
        let short = track(1, 4);
        rig.play(vec![short.clone()], 0);
        rig.library();
        rig.listen_until(Duration::ZERO, millis(1_500));
        assert!(!rig.view().play_counted, "un secondo e mezzo non basta");
        rig.listen_until(millis(1_500), millis(2_250));
        assert!(rig.view().play_counted);
        let counted: Vec<_> = rig
            .library()
            .into_iter()
            .filter_map(|c| match c {
                LibraryCmd::CountPlay { track, at } => Some((track.id, at)),
                _ => None,
            })
            .collect();
        assert_eq!(counted, [(short.id, 1_002)], "unix di avvio + i secondi passati dal primo comando");
        // Step 4.7: the same listen goes only once to the social domain too (the profile).
        assert_eq!(rig.playback.take_listens(), [short.id]);
        rig.listen_until(millis(2_250), millis(3_000));
        assert!(rig.playback.take_listens().is_empty(), "una volta per ascolto");
        assert!(
            !rig.library().iter().any(|c| matches!(c, LibraryCmd::CountPlay { .. })),
            "una volta per ascolto"
        );

        // A long one counts after thirty seconds: here it is reached with a jump forward.
        let mut rig = Rig::new();
        rig.play(vec![track(2, 180)], 0);
        rig.listen_until(Duration::ZERO, secs(1));
        assert!(!rig.view().play_counted);
        rig.cmd(PlaybackCmd::SeekBy(30));
        rig.elapse(TICK);
        rig.poll(secs(31) + TICK, false);
        assert!(rig.view().play_counted);
    }

    /// BACKLOG 6 and 15: the listened time follows the audio's position, not the ticks.
    #[test]
    fn listened_time_follows_the_audio_position() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 600)], 0);
        rig.library();

        // No sample read: the ticks pass, the position does not, and nothing is listened to.
        for _ in 0..3 {
            rig.elapse(TICK);
            rig.poll(Duration::ZERO, false);
        }
        assert_eq!(rig.playback.listened_ms, 0);

        rig.listen_until(Duration::ZERO, secs(2));
        assert_eq!(rig.playback.listened_ms, 2_000);

        // A seek is a jump, not listening: only what is heard afterwards counts.
        rig.cmd(PlaybackCmd::SeekTo(secs(100)));
        rig.elapse(TICK);
        rig.poll(secs(100) + TICK, false);
        assert_eq!(rig.playback.listened_ms, 2_250);

        // Not while paused.
        rig.cmd(PlaybackCmd::Toggle);
        let sent: Vec<_> = rig.library().into_iter().filter(|c| matches!(c, LibraryCmd::Listen(_))).collect();
        assert!(
            matches!(sent.as_slice(), [LibraryCmd::Listen(2_250)]),
            "la pausa consegna il totale: {sent:?}"
        );
        assert_eq!(rig.playback.listened_ms, 0);
    }

    #[test]
    fn listened_time_goes_to_the_library_in_groups_not_at_every_beat() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 600)], 0);
        rig.library();
        rig.listen_until(Duration::ZERO, secs(14));
        assert!(rig.library().is_empty(), "meno di quindici secondi: ancora niente");
        rig.listen_until(secs(14), secs(16));
        let sent = rig.library();
        assert!(
            matches!(sent.as_slice(), [LibraryCmd::Listen(ms)] if (15_000..=16_000).contains(ms)),
            "{sent:?}"
        );
    }

    #[test]
    fn the_clock_is_reanchored_on_transitions_and_on_drift_only() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 600)], 0);
        let anchored = Arc::clone(&rig.playback.view);

        // The tick that finds the audio where the clock computes it changes nothing.
        rig.elapse(TICK);
        rig.poll(TICK + millis(40), false);
        assert!(Arc::ptr_eq(&anchored, &rig.playback.view) || rig.view().clock == anchored.clock);
        assert_eq!(rig.view().clock, anchored.clock, "40 ms di scarto: l'ancora resta");

        // Beyond 250 ms the clock re-anchors to the true position.
        rig.elapse(TICK);
        rig.poll(secs(2), false);
        assert_eq!(rig.view().clock.position, secs(2));
        assert_eq!(rig.view().clock.at(rig.now), secs(2));

        // A seek re-anchors at once, and from stopped the position stays the same.
        rig.cmd(PlaybackCmd::SeekTo(secs(100)));
        assert_eq!(rig.view().clock.at(rig.now), secs(100));
        rig.cmd(PlaybackCmd::Toggle);
        rig.elapse(secs(10));
        assert_eq!(rig.view().clock.at(rig.now), secs(100));

        // Fully stopped (queue emptied): it goes back to the beginning.
        rig.cmd(PlaybackCmd::Clear);
        assert_eq!((rig.state(), rig.view().clock.at(rig.now)), (PlaybackState::Stopped, Duration::ZERO));
    }

    #[test]
    fn the_tick_is_armed_only_while_a_track_plays() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 60)].into(), start: 0 });
        assert!(!rig.armed, "in caricamento no");
        let generation = rig.loads()[0].1;
        rig.load_arrives(generation);
        rig.started();
        assert!((rig.armed, rig.arms) == (true, 1));
        rig.cmd(PlaybackCmd::Toggle);
        assert!(!rig.armed, "pausa");
        rig.cmd(PlaybackCmd::Toggle);
        assert!(rig.armed, "ripresa");
        rig.cmd(PlaybackCmd::Next);
        assert!(!rig.armed, "ultimo brano, niente dopo: fermo");
        let mut effects = Vec::new();
        rig.playback.close(rig.now, &mut effects);
        assert!(!effects.iter().any(|e| matches!(e, Effect::Timer { .. })));
    }

    #[test]
    fn volume_is_saved_on_release_and_the_mute_remembers_the_level() {
        let mut rig = Rig::new();
        assert!(!rig.playback.take_persist());
        rig.cmd(PlaybackCmd::Volume(0.4));
        rig.cmd(PlaybackCmd::Volume(0.5));
        assert_eq!(rig.view().volume, 0.5);
        assert!(!rig.playback.take_persist(), "il volume non salva mentre si trascina");
        assert!(matches!(rig.ops.last(), Some(AudioOp::Volume(v)) if *v == 0.5));
        rig.cmd(PlaybackCmd::Save);
        assert!(rig.playback.take_persist());
        assert_eq!(rig.playback.fields(rig.now).volume, 0.5);

        rig.cmd(PlaybackCmd::ToggleMute);
        assert!(rig.view().muted && rig.view().volume == 0.0);
        assert_eq!(rig.playback.fields(rig.now).volume, 0.5, "si salva il volume di prima del muto");
        assert!(rig.playback.take_persist());
        rig.cmd(PlaybackCmd::ToggleMute);
        assert!(!rig.view().muted && rig.view().volume == 0.5);
        rig.cmd(PlaybackCmd::ToggleMute);
        rig.cmd(PlaybackCmd::Volume(0.3));
        assert!(!rig.view().muted, "toccare il volume toglie il muto");
        rig.cmd(PlaybackCmd::Volume(7.0));
        assert_eq!(rig.view().volume, 1.0);
    }

    #[test]
    fn queue_changes_are_saved_and_a_no_op_publishes_nothing() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Enqueue(Box::new(track(1, 4))));
        rig.cmd(PlaybackCmd::Enqueue(Box::new(track(2, 4))));
        rig.cmd(PlaybackCmd::EnqueueNext(Box::new(track(3, 4))));
        let order: Vec<_> = rig.view().queue.entries().map(|(_, t)| t.id).collect();
        assert_eq!(order, [id(1), id(3), id(2)]);
        assert!(rig.playback.take_persist());

        let before = Arc::clone(&rig.playback.view);
        rig.cmd(PlaybackCmd::Move { from: 1, to: 1 });
        rig.cmd(PlaybackCmd::Move { from: 0, to: 9 });
        rig.cmd(PlaybackCmd::Remove(9));
        rig.cmd(PlaybackCmd::SeekTo(secs(3)));
        rig.cmd(PlaybackCmd::SeekFraction(0.5));
        rig.cmd(PlaybackCmd::Quality(rig.view().quality));
        rig.cmd(PlaybackCmd::Autoplay(true));
        rig.cmd(PlaybackCmd::Sleep(None));
        rig.cmd(PlaybackCmd::Group(false));
        assert!(Arc::ptr_eq(&before, &rig.playback.view), "nothing changed, nothing published");
        assert!(!rig.playback.take_persist());

        // The drag reorder on the phone: the current track stays the same.
        rig.cmd(PlaybackCmd::Move { from: 0, to: 2 });
        let order: Vec<_> = rig.view().queue.entries().map(|(_, t)| t.id).collect();
        assert_eq!(order, [id(3), id(2), id(1)]);
        assert_eq!(rig.current(), Some(id(1)), "the current entry moves with the queue");
        assert!(rig.playback.take_persist());

        rig.cmd(PlaybackCmd::Remove(0));
        rig.cmd(PlaybackCmd::ToggleShuffle);
        assert!(rig.view().queue.shuffle());
        assert_eq!(rig.view().queue.len(), 2);
    }

    #[test]
    fn the_equalizer_goes_to_the_audio_and_is_saved_on_toggle_and_preset() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::EqualizerBand { band: 2, gain: 99.0 });
        assert_eq!(rig.view().equalizer.gains[2], eq::MAX_GAIN_DB, "il guadagno si limita");
        assert!(!rig.playback.take_persist(), "una banda trascinata non salva");
        rig.cmd(PlaybackCmd::EqualizerBand { band: 99, gain: 1.0 });
        rig.cmd(PlaybackCmd::EqualizerEnabled(true));
        assert!(rig.view().equalizer.enabled && rig.playback.take_persist());
        rig.cmd(PlaybackCmd::EqualizerGains([1.0; eq::BANDS]));
        assert_eq!(rig.view().equalizer.gains, [1.0; eq::BANDS]);
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Equalizer(s) if s.enabled)));
    }

    #[test]
    fn auto_eq_caches_per_track_and_preserves_manual_gains() {
        let mut rig = Rig::new();
        let manual = [3.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.0, -3.0];
        rig.cmd(PlaybackCmd::EqualizerEnabled(true));
        rig.cmd(PlaybackCmd::EqualizerGains(manual));
        rig.cmd(PlaybackCmd::EqualizerAuto(true));
        assert!(rig.view().equalizer.auto_eq);
        assert_eq!(rig.view().equalizer.gains, manual, "manual gains must stay intact");
        assert_eq!(rig.view().auto_eq_gains, Some([0.0; eq::BANDS]));
        assert!(rig.playback.take_persist());

        // Edits aimed at the manual curve are ignored while Automatico is active.
        let before = Arc::clone(&rig.playback.view);
        rig.cmd(PlaybackCmd::EqualizerBand { band: 0, gain: -6.0 });
        rig.cmd(PlaybackCmd::EqualizerGains([5.0; eq::BANDS]));
        assert_eq!(rig.view().equalizer.gains, manual);
        assert!(Arc::ptr_eq(&before, &rig.playback.view), "nothing changed, nothing published");
        assert!(!rig.playback.take_persist());

        let t1 = track(1, 180);
        let t2 = track(2, 180);
        rig.play(vec![t1.clone(), t2.clone()], 0);

        let curve1 = [-2.5, -2.0, -1.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.0, 1.5];
        rig.audio(AudioFact::Polled {
            position: secs(5),
            finished: false,
            seek_failed: false,
            measured_auto_eq: Some((t1.id, curve1)),
        });
        assert_eq!(rig.view().auto_eq_gains, Some(curve1));
        assert_eq!(rig.view().equalizer.gains, manual);

        // Switching to t2 resets live curve to neutral while measuring.
        rig.cmd(PlaybackCmd::Next);
        let (_, g2) = rig.loads().pop().unwrap();
        rig.load_arrives(g2);
        rig.started();
        assert_eq!(rig.view().auto_eq_gains, Some([0.0; eq::BANDS]));

        // Switching back to t1 applies cached curve1 immediately on AudioOp::Play!
        rig.ops.clear();
        rig.cmd(PlaybackCmd::Previous);
        let (_, g1) = rig.loads().pop().unwrap();
        rig.load_arrives(g1);
        assert_eq!(rig.view().auto_eq_gains, Some(curve1));
        assert!(rig.ops.iter().any(|op| matches!(
            op,
            AudioOp::Play { track_id, cached_auto_eq: Some(c), .. } if *track_id == t1.id && *c == curve1
        )));

        // Disabling Auto EQ restores manual gains view and clears live auto curve.
        rig.cmd(PlaybackCmd::EqualizerAuto(false));
        assert_eq!(rig.view().auto_eq_gains, None);
        assert_eq!(rig.view().equalizer.gains, manual);
    }

    #[test]
    fn a_failed_seek_is_reported_once() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60)], 0);
        let mut effects = Vec::new();
        rig.playback.fire(Timer::Tick, rig.now, &mut effects);
        rig.record(effects);
        rig.audio(AudioFact::Polled {
            position: Duration::ZERO,
            finished: false,
            seek_failed: true,
            measured_auto_eq: None,
        });
        assert!(matches!(&rig.view().event, Some(Raised { seq: 1, event: PlaybackEvent::SeekFailed })));
    }

    // ---------- Step 4.3b: text, radio, albums, mixes, system and Discord ----------

    fn page(artist: &Track, tracks: Vec<Track>) -> ArtistPage {
        ArtistPage {
            id: artist.artist.id,
            name: artist.artist.name.clone(),
            image_url: None,
            albums: Vec::new(),
            tracks,
        }
    }

    fn lyrics_jobs(rig: &mut Rig) -> Vec<Uuid> {
        let jobs = std::mem::take(&mut rig.jobs);
        let (lyrics, other): (Vec<_>, Vec<_>) =
            jobs.into_iter().partition(|job| matches!(job, Job::Lyrics { .. }));
        rig.jobs = other;
        lyrics
            .into_iter()
            .filter_map(|job| match job {
                Job::Lyrics { track_id, .. } => Some(track_id),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn lyrics_load_only_while_a_frontend_wants_them_and_follow_the_track() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60), track(2, 60), track(3, 60)], 0);
        assert!(lyrics_jobs(&mut rig).is_empty(), "nessuno li mostra: nessuna richiesta");
        assert_eq!(rig.view().lyrics, LyricsView::default());

        // A frontend wants them: those of the current track are asked, once only.
        rig.cmd(PlaybackCmd::Lyrics(true));
        assert_eq!(lyrics_jobs(&mut rig), vec![id(1)]);
        assert_eq!(rig.view().lyrics, LyricsView { track: Some(id(1)), state: LyricsState::Loading });
        rig.cmd(PlaybackCmd::Lyrics(true));
        assert!(lyrics_jobs(&mut rig).is_empty());

        let text = Arc::new(Text { lines: Vec::new(), plain: Some("ciao".into()) });
        rig.done(Done::Lyrics { track_id: id(1), result: Ok(Arc::clone(&text)) });
        assert_eq!(rig.view().lyrics.state, LyricsState::Ready(Arc::clone(&text)));

        // Another track: the new ones are asked, and the reply for the old one does not count.
        rig.cmd(PlaybackCmd::Next);
        assert_eq!(lyrics_jobs(&mut rig), vec![id(2)]);
        rig.done(Done::Lyrics { track_id: id(1), result: Ok(Arc::clone(&text)) });
        assert_eq!(rig.view().lyrics, LyricsView { track: Some(id(2)), state: LyricsState::Loading });

        // A text that does not arrive is retried only if the frontend asks for it.
        rig.done(Done::Lyrics { track_id: id(2), result: Err(AppError::Network) });
        assert_eq!(rig.view().lyrics.state, LyricsState::Failed(AppError::Network));
        rig.cmd(PlaybackCmd::Lyrics(true));
        assert_eq!(lyrics_jobs(&mut rig), vec![id(2)]);

        // The panel closes: the following tracks no longer ask for anything.
        rig.cmd(PlaybackCmd::Lyrics(false));
        rig.cmd(PlaybackCmd::Next);
        assert!(lyrics_jobs(&mut rig).is_empty());
        assert_eq!(rig.view().lyrics.track, Some(id(2)));
    }

    #[test]
    fn a_radio_plays_its_artist_then_discoveries_and_only_the_last_request_counts() {
        let mut rig = Rig::new();
        let start = track(1, 60);
        let pool: Arc<[Track]> = (10..30).map(|n| track(n, 60)).collect::<Vec<_>>().into();
        rig.playback.set_pool(Some(&pool));
        rig.cmd(PlaybackCmd::StartRadio(Box::new(start.clone())));
        let first = match rig.jobs.pop() {
            Some(Job::Radio { ticket, start, .. }) => (ticket, start),
            other => panic!("{other:?}"),
        };
        // Meanwhile another is chosen: the radio arrives late and changes nothing.
        rig.play(vec![track(5, 60)], 0);
        rig.done(Done::Radio {
            ticket: first.0,
            start: first.1.clone(),
            result: Ok(Box::new(page(&start, vec![track(4, 60)]))),
        });
        assert_eq!(rig.current(), Some(id(5)));
        assert!(rig.view().event.is_none());

        // This time it is the last request.
        rig.jobs.clear();
        rig.cmd(PlaybackCmd::StartRadio(Box::new(start.clone())));
        // (A track is playing, so automatic playback asks too: the radio's job is the one that counts.)
        let ticket = match rig.jobs.iter().find(|job| matches!(job, Job::Radio { .. })) {
            Some(Job::Radio { ticket, .. }) => *ticket,
            other => panic!("{other:?}"),
        };
        let own: Vec<Track> = (3..40).step_by(3).map(|n| track(n, 60)).collect();
        rig.done(Done::Radio {
            ticket,
            start: Box::new(start.clone()),
            result: Ok(Box::new(page(&start, own))),
        });
        assert_eq!(rig.current(), Some(id(1)), "parte da lui");
        assert!(rig.view().queue.len() > 10 && rig.view().queue.len() <= RADIO_SIZE);
        assert!(matches!(rig.state(), PlaybackState::Loading { .. }));
        assert!(
            matches!(&rig.view().event, Some(Raised { event: PlaybackEvent::RadioStarted(t), .. }) if t.id == id(1))
        );

        // If the artist does not answer, the radio starts anyway from the recent catalog.
        let mut rig = Rig::new();
        rig.playback.set_pool(Some(&pool));
        rig.cmd(PlaybackCmd::StartRadio(Box::new(start.clone())));
        let ticket = match rig.jobs.pop() {
            Some(Job::Radio { ticket, .. }) => ticket,
            other => panic!("{other:?}"),
        };
        rig.done(Done::Radio { ticket, start: Box::new(start), result: Err(AppError::Network) });
        assert_eq!(rig.current(), Some(id(1)));
        assert!(rig.view().queue.len() > 1);
    }

    #[test]
    fn an_album_plays_from_the_start_and_a_failure_is_reported() {
        let album = |tracks: Vec<Track>| Album {
            id: Uuid::from_u128(77),
            title: "Album".into(),
            released_on: None,
            artist: track(1, 60).artist,
            cover_url: None,
            tracks,
        };
        let ask = |rig: &mut Rig| {
            rig.cmd(PlaybackCmd::PlayAlbum(Uuid::from_u128(77)));
            match rig.jobs.pop() {
                Some(Job::Album { id, ticket, .. }) => {
                    assert_eq!(id, Uuid::from_u128(77));
                    ticket
                }
                other => panic!("{other:?}"),
            }
        };
        let mut rig = Rig::new();
        let ticket = ask(&mut rig);
        rig.done(Done::Album { ticket, result: Ok(Box::new(album(vec![track(7, 60), track(8, 60)]))) });
        assert_eq!(rig.current(), Some(id(7)));
        assert_eq!(rig.view().queue.len(), 2);
        assert!(matches!(&rig.view().event, Some(Raised { event: PlaybackEvent::AlbumStarted, .. })));
        assert_eq!(rig.loads().len(), 1, "il primo brano si carica");

        // An empty album does nothing; an error is said.
        let ticket = ask(&mut rig);
        rig.done(Done::Album { ticket, result: Ok(Box::new(album(Vec::new()))) });
        assert_eq!(rig.current(), Some(id(7)));
        let ticket = ask(&mut rig);
        rig.done(Done::Album { ticket, result: Err(AppError::Network) });
        assert!(matches!(
            &rig.view().event,
            Some(Raised { event: PlaybackEvent::PlayFailed(AppError::Network), .. })
        ));

        // A reply superseded by the choice of another track does not overtake it.
        let ticket = ask(&mut rig);
        rig.cmd(PlaybackCmd::PlayAt(1));
        rig.done(Done::Album { ticket, result: Ok(Box::new(album(vec![track(9, 60)]))) });
        assert_eq!(rig.current(), Some(id(8)));
    }

    #[test]
    fn a_mix_plays_from_the_feed_and_an_unknown_one_does_nothing() {
        use crate::config::taste::Mix;
        let mut rig = Rig::new();
        let feed = Arc::new(Feed {
            mixes: vec![Mix {
                title: "Mix".into(),
                subtitle: String::new(),
                tracks: vec![track(3, 60), track(4, 60)],
            }],
            ..Feed::default()
        });
        rig.cmd(PlaybackCmd::PlayMix(0));
        assert!(rig.view().queue.is_empty(), "senza feed non c'è nessun mix");
        rig.playback.set_feed(&feed);
        rig.cmd(PlaybackCmd::PlayMix(5));
        assert!(rig.view().queue.is_empty());
        rig.cmd(PlaybackCmd::PlayMix(0));
        assert_eq!(rig.current(), Some(id(3)));
        assert_eq!(rig.view().queue.len(), 2);
        assert_eq!(rig.loads().len(), 1);
    }

    /// A frontend with the media link ready.
    fn rig_with_media() -> Rig {
        let mut rig = Rig::new();
        let mut effects = Vec::new();
        rig.playback.media_ready(rig.now, &mut effects);
        rig.record(effects);
        rig
    }

    fn shown(rig: &mut Rig) -> Vec<Option<(String, bool)>> {
        std::mem::take(&mut rig.media)
            .into_iter()
            .filter_map(|op| match op {
                MediaOp::Show(now) => Some(now.map(|now| (now.title, now.playing))),
                MediaOp::Volume(_) => None,
            })
            .collect()
    }

    #[test]
    fn the_system_is_told_at_a_transition_and_never_at_a_beat() {
        let mut rig = rig_with_media();
        // As soon as it is ready: nothing plays, and the volume.
        assert_eq!(shown(&mut rig), vec![None]);
        rig.media.clear();

        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 60)].into(), start: 0 });
        // The track that loads does not play yet: the system knows nothing about it.
        assert!(shown(&mut rig).is_empty());
        let (_, generation) = rig.loads().pop().expect("un caricamento");
        rig.load_arrives(generation);
        rig.started();
        assert_eq!(shown(&mut rig), vec![Some(("Brano 1".to_string(), true))]);

        // Ticks that change nothing say nothing to the system.
        rig.listen_until(Duration::ZERO, secs(3));
        assert!(rig.media.is_empty(), "{:?}", rig.media);

        // A jump, the pause and the resume do, each once; the position is that of the clock.
        rig.cmd(PlaybackCmd::SeekTo(secs(30)));
        let positions: Vec<Duration> = std::mem::take(&mut rig.media)
            .into_iter()
            .filter_map(|op| match op {
                MediaOp::Show(Some(now)) => Some(now.position),
                _ => None,
            })
            .collect();
        assert_eq!(positions, vec![secs(30)]);
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(shown(&mut rig), vec![Some(("Brano 1".to_string(), false))]);
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(shown(&mut rig), vec![Some(("Brano 1".to_string(), true))]);

        // The queue emptied: the system goes back to "niente".
        rig.cmd(PlaybackCmd::Clear);
        assert_eq!(shown(&mut rig), vec![None]);
    }

    #[test]
    fn the_volume_reaches_the_system_once_per_change() {
        let mut rig = rig_with_media();
        rig.media.clear();
        rig.cmd(PlaybackCmd::Volume(0.4));
        rig.cmd(PlaybackCmd::Volume(0.4));
        let volumes: Vec<f32> = std::mem::take(&mut rig.media)
            .into_iter()
            .filter_map(|op| match op {
                MediaOp::Volume(volume) => Some(volume),
                MediaOp::Show(_) => None,
            })
            .collect();
        assert_eq!(volumes, vec![0.4]);
    }

    #[test]
    fn the_cover_pixels_are_shown_only_for_the_current_track() {
        let mut rig = rig_with_media();
        let mut with_cover = track(1, 60);
        with_cover.cover_url = Some("https://covers.example/1.jpg".into());
        rig.play(vec![with_cover], 0);
        rig.media.clear();
        let art = |url: &str| {
            PlaybackCmd::Artwork(Box::new(Artwork {
                url: url.into(),
                side: 2,
                rgba: bytes::Bytes::from_static(&[0; 16]),
            }))
        };
        // Another track's cover is not needed.
        rig.cmd(art("https://covers.example/other.jpg"));
        assert!(rig.media.is_empty());
        // The current track's one is received by the system, once.
        rig.cmd(art("https://covers.example/1.jpg"));
        let artwork: Vec<Option<u32>> = std::mem::take(&mut rig.media)
            .into_iter()
            .filter_map(|op| match op {
                MediaOp::Show(Some(now)) => Some(now.artwork.map(|(side, _)| side)),
                _ => None,
            })
            .collect();
        assert_eq!(artwork, vec![Some(2)]);
    }

    #[test]
    fn system_commands_become_the_listeners_commands() {
        use crate::media::Event;
        let command = |rig: &mut Rig, event: Event| {
            let mut effects = Vec::new();
            rig.playback.media(event, rig.now, &mut effects);
            rig.record(effects);
        };
        let mut rig = Rig::new();
        rig.play(vec![track(1, 120), track(2, 120)], 0);

        // "Play" while playing does nothing; "Pause" pauses; "Play" resumes.
        command(&mut rig, Event::Play);
        assert!(rig.view().is_playing());
        command(&mut rig, Event::Pause);
        assert_eq!(rig.state(), PlaybackState::Paused);
        command(&mut rig, Event::Pause);
        assert_eq!(rig.state(), PlaybackState::Paused);
        command(&mut rig, Event::Play);
        assert!(rig.view().is_playing());
        command(&mut rig, Event::Toggle);
        assert_eq!(rig.state(), PlaybackState::Paused);

        command(&mut rig, Event::SetPosition(secs(40)));
        assert_eq!(rig.view().clock.position, secs(40));
        command(&mut rig, Event::SeekBy(-10));
        assert_eq!(rig.view().clock.position, secs(30));
        command(&mut rig, Event::Next);
        assert_eq!(rig.current(), Some(id(2)));
        command(&mut rig, Event::Previous);
        assert_eq!(rig.current(), Some(id(1)));

        // The volume from the system is saved, as the released slider.
        command(&mut rig, Event::SetVolume(0.3));
        assert!((rig.view().volume - 0.3).abs() < f32::EPSILON);
        assert!(rig.playback.take_persist());

        // "Raise" reaches the frontend as an event.
        command(&mut rig, Event::Raise);
        assert!(matches!(&rig.view().event, Some(Raised { event: PlaybackEvent::Raise, .. })));
    }

    #[test]
    fn discord_follows_the_setting_and_shows_only_what_plays() {
        let mut rig = Rig::new();
        let set = |rig: &mut Rig, on: bool, app: &str| {
            let mut effects = Vec::new();
            rig.playback.set_discord(on, app, rig.now, &mut effects);
            rig.record(effects);
        };
        let ops = |rig: &mut Rig| -> Vec<String> {
            std::mem::take(&mut rig.discord)
                .into_iter()
                .map(|op| match op {
                    DiscordOp::Start(id) => format!("start {id}"),
                    DiscordOp::Stop => "stop".into(),
                    DiscordOp::Set(None) => "nothing".into(),
                    DiscordOp::Set(Some(now)) => format!("{} @ {:?}", now.title, now.position),
                })
                .collect()
        };

        // Off, or with the same value: nothing.
        set(&mut rig, false, "123");
        assert!(ops(&mut rig).is_empty());
        set(&mut rig, true, " 123 ");
        assert_eq!(ops(&mut rig), vec!["start 123", "nothing"]);
        set(&mut rig, true, "123");
        assert!(ops(&mut rig).is_empty(), "nessun cambiamento");

        // It plays: Discord shows it; the ticks do not; paused it disappears; a jump sends it again.
        rig.play(vec![track(1, 60)], 0);
        let after_play = ops(&mut rig);
        assert_eq!(after_play.last().map(String::as_str), Some("Brano 1 @ 0ns"), "{after_play:?}");
        rig.listen_until(Duration::ZERO, secs(2));
        assert!(ops(&mut rig).is_empty());
        rig.cmd(PlaybackCmd::SeekTo(secs(20)));
        assert_eq!(ops(&mut rig), vec!["Brano 1 @ 20s"]);
        rig.cmd(PlaybackCmd::Toggle);
        assert_eq!(ops(&mut rig), vec!["nothing"]);

        // The app changes: the thread restarts; the switch off stops it.
        set(&mut rig, true, "456");
        assert_eq!(ops(&mut rig), vec!["stop", "start 456", "nothing"]);
        set(&mut rig, false, "456");
        assert_eq!(ops(&mut rig), vec!["stop"]);
    }

    // ---------- Group (jam) ----------

    fn align(tracks: Option<Vec<Track>>, index: usize, position: Duration, playing: bool) -> PlaybackCmd {
        PlaybackCmd::Align(Box::new(Align { tracks, index, position, playing }))
    }

    #[test]
    fn a_group_track_starts_at_the_shared_position_and_stays_paused_if_the_group_is() {
        let mut rig = Rig::new();
        let queue = vec![track(1, 200), track(2, 200)];
        rig.cmd(align(Some(queue.clone()), 1, secs(30), false));
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) });
        let (_, generation) = rig.loads().pop().expect("a load");
        // The same reply from the group arrives again while the track loads: the position is remembered,
        // without starting again.
        rig.cmd(align(None, 1, secs(31), false));
        assert!(rig.loads().is_empty());

        rig.load_arrives(generation);
        rig.started();
        assert_eq!(rig.state(), PlaybackState::Paused, "il gruppo è in pausa: ci si ferma lì");
        assert_eq!(rig.view().clock.at(rig.now), secs(31));
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Seek(at) if *at == secs(31))));
        assert!(!rig.armed);
    }

    #[test]
    fn aligning_to_the_group_seeks_on_drift_and_follows_its_pause() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 200), track(2, 200)], 0);
        rig.ops.clear();
        // Same track, a few tenths of difference: nothing to do.
        rig.cmd(align(None, 0, millis(500), true));
        assert!(rig.ops.is_empty());
        // Beyond the threshold one moves, and if the group is paused one stops there.
        rig.cmd(align(None, 0, secs(60), false));
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Seek(at) if *at == secs(60))));
        assert_eq!(rig.state(), PlaybackState::Paused);
        // Another track of the group loads from the start.
        rig.cmd(align(None, 1, secs(5), true));
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(2) });
    }

    /// The seeks the audio was asked for, in order.
    fn seeks(rig: &Rig) -> Vec<Duration> {
        rig.ops
            .iter()
            .filter_map(|op| match op {
                AudioOp::Seek(at) => Some(*at),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_shared_link_starts_the_track_at_its_point_without_a_seek_that_would_be_ignored() {
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::PlayFrom {
            track: Box::new(track(1, 200)),
            seek: DeepLinkSeek::PositionMs(45_000),
        });
        // A seek sent now would be ignored: the track is still loading.
        rig.cmd(PlaybackCmd::SeekTo(secs(99)));
        assert!(seeks(&rig).is_empty());
        let (_, generation) = rig.loads().pop().expect("a load");
        rig.load_arrives(generation);
        assert!(seeks(&rig).is_empty(), "applied when the audio has opened the track");
        rig.audio(AudioFact::Started(Ok(())));
        assert_eq!(seeks(&rig), [secs(45)], "the point is applied as the track starts");
        assert!(rig.view().is_playing());
        assert_eq!(rig.view().clock.at(rig.now), secs(45));
        assert_eq!(rig.view().queue.len(), 1);
    }

    #[test]
    fn a_shared_link_counts_its_wall_clock_point_when_the_audio_opens_and_clamps_it() {
        let mut rig = Rig::new();
        let started_30s_ago = crate::deep_link::now_epoch_ms().saturating_sub(30_000);
        rig.cmd(PlaybackCmd::PlayFrom {
            track: Box::new(track(1, 200)),
            seek: DeepLinkSeek::StartedAtEpochMs(started_30s_ago),
        });
        let (_, generation) = rig.loads().pop().expect("a load");
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Ok(())));
        let [at] = seeks(&rig)[..] else { panic!("{:?}", seeks(&rig)) };
        assert!(at >= secs(30) && at < secs(40), "{at:?}");

        // Past the end: the end of the track. Zero: no seek at all.
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::PlayFrom {
            track: Box::new(track(1, 20)),
            seek: DeepLinkSeek::PositionMs(90_000),
        });
        let (_, generation) = rig.loads().pop().expect("a load");
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Ok(())));
        assert_eq!(seeks(&rig), [secs(20)]);
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::PlayFrom { track: Box::new(track(1, 20)), seek: DeepLinkSeek::PositionMs(0) });
        let (_, generation) = rig.loads().pop().expect("a load");
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Ok(())));
        assert!(seeks(&rig).is_empty());
    }

    #[test]
    fn closing_stops_the_audio_and_hands_the_listened_time_over() {
        let mut rig = Rig::new();
        rig.play(vec![track(1, 600)], 0);
        rig.library();
        rig.listen_until(Duration::ZERO, secs(2));
        let mut effects = Vec::new();
        rig.playback.close(rig.now, &mut effects);
        rig.record(effects);
        assert!(rig.ops.iter().any(|op| matches!(op, AudioOp::Stop)));
        assert!(matches!(rig.library().as_slice(), [LibraryCmd::Listen(2_000)]));
        assert!(!rig.armed);
    }

    // ---------- Tracks on the device (step 4.6b) ----------

    /// A file of `size` bytes in a new folder, for the tests that really open it.
    fn local_file(size: usize) -> LocalFile {
        let dir = std::env::temp_dir().join(format!("psytify-playback-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("brano.flac");
        std::fs::write(&path, vec![0u8; size]).unwrap();
        LocalFile { path, size: size as u64 }
    }

    fn local_map(entries: &[(u128, &LocalFile)]) -> Arc<HashMap<Uuid, LocalFile>> {
        Arc::new(entries.iter().map(|(n, file)| (id(*n), (*file).clone())).collect())
    }

    /// The loads asked since last time, with each one's local file.
    fn load_jobs(rig: &mut Rig) -> Vec<(Uuid, u64, Option<LocalFile>)> {
        let jobs = std::mem::take(&mut rig.jobs);
        jobs.into_iter()
            .filter_map(|job| match job {
                Job::Load { track_id, generation, local, .. } => Some((track_id, generation, local)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_track_saved_on_the_device_loads_from_its_file_and_gets_no_warm_head() {
        let file = local_file(10);
        let mut rig = Rig::new();
        rig.playback.set_local(&local_map(&[(1, &file), (2, &file)]));
        rig.cmd(PlaybackCmd::Play {
            tracks: vec![track(1, 200), track(2, 200), track(3, 200)].into(),
            start: 0,
        });
        let loads = load_jobs(&mut rig);
        assert_eq!(loads, [(id(1), 1, Some(file.clone()))], "il file locale ha la precedenza");

        rig.load_arrives(1);
        rig.started();
        let warmed: Vec<Uuid> = rig
            .jobs
            .iter()
            .filter_map(|job| match job {
                Job::Warm { track_id, .. } => Some(*track_id),
                _ => None,
            })
            .collect();
        assert_eq!(warmed, [id(3)], "il brano 2 è sul dispositivo: nessuna testata calda dalla rete");
    }

    #[test]
    fn the_local_file_beats_the_cached_stream_of_a_previous_listen() {
        let file = local_file(10);
        let mut rig = Rig::new();
        rig.play(vec![track(1, 200)], 0);
        rig.jobs.clear();
        // Without a local file, listening again reuses the buffer in memory: no loading.
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200)].into(), start: 0 });
        assert!(load_jobs(&mut rig).is_empty());
        rig.started();

        // Downloaded in the meantime: it plays from the file, not from the buffer.
        rig.playback.set_local(&local_map(&[(1, &file)]));
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200)].into(), start: 0 });
        assert_eq!(load_jobs(&mut rig).len(), 1);
    }

    #[test]
    fn a_saved_file_that_could_not_open_is_reported_once_for_the_current_track_only() {
        let file = local_file(10);
        let mut rig = Rig::new();
        rig.playback.set_local(&local_map(&[(1, &file)]));
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200)].into(), start: 0 });
        let (_, generation, _) = load_jobs(&mut rig).pop().expect("a load");

        // A reply from a superseded load says nothing about the track now playing.
        rig.done(Done::Loaded {
            generation: generation + 7,
            result: Ok(StreamBuffer::new()),
            lost: Some(LostReason::Missing),
        });
        assert!(rig.playback.take_lost_files().is_empty());

        // The file was not there: the track came from the network and the domain tells the downloads.
        rig.done(Done::Loaded {
            generation,
            result: Ok(StreamBuffer::new()),
            lost: Some(LostReason::Missing),
        });
        assert_eq!(rig.playback.take_lost_files(), [(id(1), LostReason::Missing)]);
        assert!(rig.playback.take_lost_files().is_empty(), "si svuota");
        rig.started();
        assert!(rig.view().is_playing());
    }

    #[test]
    fn a_saved_file_that_does_not_decode_falls_back_to_the_network_once() {
        let file = local_file(10);
        let mut rig = Rig::new();
        rig.playback.set_local(&local_map(&[(1, &file)]));
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 200)].into(), start: 0 });
        let (_, generation, _) = load_jobs(&mut rig).pop().expect("a load");
        let from_disk = StreamBuffer::open_file(&file.path, file.size).unwrap();
        rig.done(Done::Loaded { generation, result: Ok(from_disk), lost: None });
        assert_eq!(rig.plays_asked(), 1);

        // The audio output does not decode it: no error, the track restarts from the network, without a local file.
        rig.audio(AudioFact::Started(Err(AppError::AudioDecode)));
        assert!(matches!(rig.state(), PlaybackState::Loading { .. }), "{:?}", rig.state());
        assert_eq!(rig.playback.take_lost_files(), [(id(1), LostReason::Changed)]);
        assert_eq!(load_jobs(&mut rig), [(id(1), generation, None)]);

        rig.load_arrives(generation);
        rig.started();
        assert!(rig.view().is_playing());
        // A network source that does not decode is no lost file: its other quality is tried.
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(2, 200)].into(), start: 0 });
        let (_, generation, _) = load_jobs(&mut rig).pop().expect("a load");
        rig.load_arrives(generation);
        rig.audio(AudioFact::Started(Err(AppError::AudioDecode)));
        assert!(rig.playback.take_lost_files().is_empty());
        assert_eq!(qualities(&mut rig), [Quality::Standard]);
    }

    #[test]
    fn the_load_job_opens_the_local_file_from_disk_and_falls_back_when_it_is_gone() {
        let file = local_file(2048);
        let load = |local: Option<LocalFile>| Job::Load {
            api: ApiClient::new("http://127.0.0.1:9"),
            track_id: id(1),
            quality: Quality::Lossless,
            generation: 4,
            local,
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let Done::Loaded { generation: 4, result: Ok(stream), lost: None } =
            runtime.block_on(load(Some(file.clone())).run())
        else {
            panic!("the file opens")
        };
        assert!(stream.is_file() && stream.is_complete());

        // The file has gone: it falls back to the network (here a closed port) and says why.
        std::fs::remove_file(&file.path).unwrap();
        let Done::Loaded { result: Err(_), lost, .. } = runtime.block_on(load(Some(file)).run()) else {
            panic!("falls back to the network and fails")
        };
        assert_eq!(lost, Some(LostReason::Missing));
    }

    #[test]
    fn stream_url_429_retries_with_backoff_and_cancels_on_skip() {
        let limited = || AppError::Api { status: 429, code: "rate_limited".into(), message: "429".into() };
        let mut rig = Rig::new();
        rig.cmd(PlaybackCmd::Play { tracks: vec![track(1, 60), track(2, 60)].into(), start: 0 });
        let (_, generation, _) = load_jobs(&mut rig).pop().unwrap();

        // First 429: stays Loading and schedules RetryLoad after STREAM_RATE_LIMIT_MIN (5s).
        rig.done(Done::Loaded { generation, result: Err(limited()), lost: None });
        assert_eq!(rig.state(), PlaybackState::Loading { track_id: id(1) });
        assert_eq!(rig.retry_loads, [Some(STREAM_RATE_LIMIT_MIN)]);

        // Timer fires: retries Load once with doubled next backoff if 429 happens again.
        let mut effects = Vec::new();
        rig.elapse(STREAM_RATE_LIMIT_MIN);
        rig.playback.fire(Timer::RetryLoad, rig.now, &mut effects);
        rig.record(effects);
        assert_eq!(load_jobs(&mut rig), [(id(1), generation, None)]);

        rig.done(Done::Loaded { generation, result: Err(limited()), lost: None });
        assert_eq!(rig.retry_loads, [Some(STREAM_RATE_LIMIT_MIN), Some(STREAM_RATE_LIMIT_MIN * 2)]);

        // Skipping to another track cancels the pending RetryLoad timer.
        rig.cmd(PlaybackCmd::Next);
        assert_eq!(rig.retry_loads.last(), Some(&None));
        let (_, gen2, _) = load_jobs(&mut rig).pop().unwrap();

        // Exhausting retries surfaces the 429 error.
        for _ in 0..=MAX_LOAD_RATE_LIMIT_RETRIES {
            rig.done(Done::Loaded { generation: gen2, result: Err(limited()), lost: None });
            if matches!(rig.state(), PlaybackState::Loading { .. }) {
                let mut effects = Vec::new();
                rig.playback.fire(Timer::RetryLoad, rig.now, &mut effects);
                rig.record(effects);
                let _ = load_jobs(&mut rig);
            }
        }
        assert!(matches!(rig.state(), PlaybackState::Error(_)));
        assert_eq!(stream_rate_limit_wait(0, Some(secs(18))), secs(18));
    }

    #[test]
    fn warm_and_prefetch_pause_during_429_cooldown() {
        let limited = AppError::Api { status: 429, code: "rate_limited".into(), message: "429".into() };
        let mut rig = Rig::new();
        rig.play(vec![track(1, 60)], 0);
        rig.cmd(PlaybackCmd::Warm(id(2)));
        let warm_count = rig.jobs.iter().filter(|j| matches!(j, Job::Warm { .. })).count();
        assert_eq!(warm_count, 1);
        rig.jobs.clear();

        rig.done(Done::Warmed { track_id: id(2), quality: Quality::Lossless, result: Err(limited) });
        rig.cmd(PlaybackCmd::Warm(id(3)));
        assert!(
            !rig.jobs.iter().any(|j| matches!(j, Job::Warm { .. })),
            "warm requests must be suppressed during 429 cooldown"
        );

        rig.elapse(WARM_RATE_LIMIT_COOLDOWN);
        rig.cmd(PlaybackCmd::Warm(id(3)));
        assert!(
            rig.jobs.iter().any(|j| matches!(j, Job::Warm { track_id, .. } if *track_id == id(3))),
            "warm resumes after cooldown"
        );
    }
}
