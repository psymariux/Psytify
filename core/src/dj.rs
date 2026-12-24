//! Interactive DJ engine: builds curated 4-5 track sets by vibe, writes a short Italian commentary
//! (`script.rs`), fetches neural TTS audio from `POST /v1/dj/speak`, plays it over the dedicated voice
//! channel, and moves on to a new set every 4 tracks.
//!
//! **The song is never heard under the voice.** A set starts with its first track *held*: opened and
//! waiting silent at 0:00 ([`PlaybackCmd::PlayHeld`]). It is released ([`PlaybackCmd::Release`]) when the
//! voice has finished, and at once when there is nothing to wait for: the voice is muted, the TTS failed,
//! it did not arrive within [`SPEAK_DEADLINE`], the listener stopped the DJ or muted it during the speech,
//! or skipped to another track.
//!
//! **Set changes are instant.** When the last track of a set starts, the next set is built and its speech
//! is fetched while that track plays, and playback is told to stop when it ends
//! ([`PlaybackCmd::StopAfter`]): the new set replaces the next track with its voice already in hand, and no
//! sound of the old queue leaks through.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::api::{ApiClient, SourceItem, SourcePlaylist, Track};
use crate::auth::Session;
use crate::config;
use crate::config::taste;
use crate::effect::{self, Effect, TimerKey};
use crate::error::AppError;
use crate::mixes::{MixKind, build_personal_mixes_from_excluding};
use crate::player::PlaybackState;
use crate::state::downloads::DownloadsView;
use crate::state::library::LibraryView;
use crate::state::playback::{AudioOp, PlaybackCmd, PlaybackView};

/// Number of tracks played before the DJ automatically transitions to a fresh set + spoken intro.
pub const TRACKS_PER_SET: usize = 4;
/// Number of tracks queued per DJ set (4 main tracks + 1 lead-in buffer).
const SET_QUEUE_SIZE: usize = 5;
/// How often the DJ polls `AudioOutput::is_voice_playing` while speaking.
pub const VOICE_POLL: Duration = Duration::from_millis(100);
/// How long the first track of a set waits, silent, for the voice to arrive before the music starts anyway.
pub const SPEAK_DEADLINE: Duration = Duration::from_millis(3_500);
/// The longest the held song waits for a voice that is playing: a stalled output (device gone, audio
/// focus lost) must not leave the listener in silence.
pub const VOICE_LIMIT: Duration = Duration::from_secs(30);

/// Tracks a request looks for: enough for a few sets that stay on it.
const REQUEST_TRACKS: usize = 14;
/// The official catalogue refuses for a few seconds when it is asked too much: how long before asking again.
const REQUEST_PAUSE: Duration = Duration::from_secs(4);
/// Playlists of the official catalogue tried for a genre or a period, until one opens.
const REQUEST_PLAYLISTS: usize = 4;
/// Tracks of the official catalogue brought to the server for one request, and how many at a time (the server
/// needs seconds for each, and answers «too many requests» to a burst).
const REQUEST_IMPORTS: usize = 6;
const REQUEST_IMPORTS_AT_ONCE: usize = 3;
/// After this long a request plays with what it has found, even if more is on its way.
const REQUEST_BUDGET: Duration = Duration::from_secs(20);

mod request;
mod script;
pub use request::{DjRequest, MAX_REQUEST_CHARS};
pub use script::{DjScriptContext, generate_dj_script, speakable};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DjVibe {
    #[default]
    Auto,
    Energia,
    Notturno,
    Classici,
    Scoperta,
    Focus,
}

impl DjVibe {
    pub const ALL: [Self; 6] =
        [Self::Auto, Self::Energia, Self::Notturno, Self::Classici, Self::Scoperta, Self::Focus];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Energia => "Energia",
            Self::Notturno => "Notturno",
            Self::Classici => "Classici",
            Self::Scoperta => "Scoperta",
            Self::Focus => "Focus",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Energia,
            Self::Energia => Self::Notturno,
            Self::Notturno => Self::Classici,
            Self::Classici => Self::Scoperta,
            Self::Scoperta => Self::Focus,
            Self::Focus => Self::Auto,
        }
    }

    /// Resolves `Auto` into a concrete vibe from the hour of day (`0..=23`).
    pub fn resolve(self, hour: u8) -> Self {
        match self {
            Self::Auto => match hour {
                6..=11 => Self::Energia,
                12..=17 => Self::Focus,
                18..=21 => Self::Classici,
                _ => Self::Notturno,
            },
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DjVoice {
    #[default]
    Diego,
    Isabella,
    Giuseppe,
}

impl DjVoice {
    pub const ALL: [Self; 3] = [Self::Diego, Self::Isabella, Self::Giuseppe];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Diego => "diego",
            Self::Isabella => "isabella",
            Self::Giuseppe => "giuseppe",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Diego => "Diego",
            Self::Isabella => "Isabella",
            Self::Giuseppe => "Giuseppe",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DjPhase {
    #[default]
    Idle,
    Preparing,
    Speaking,
    Playing,
}

/// Where a request of the listener is.
#[derive(Debug, Clone, PartialEq)]
pub enum DjAskState {
    /// Looking for the tracks: what was playing goes on.
    Searching,
    /// The sets answer the request.
    Playing,
    /// Nothing was found for it: what was playing goes on.
    NotFound,
    /// The search did not work.
    Failed(AppError),
}

/// What the listener asked the DJ in words.
#[derive(Debug, Clone, PartialEq)]
pub struct DjAsk {
    pub text: String,
    pub state: DjAskState,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DjView {
    pub phase: DjPhase,
    pub vibe: DjVibe,
    pub effective_vibe: DjVibe,
    pub voice: DjVoice,
    pub muted: bool,
    pub caption: Option<String>,
    pub set_tracks: Arc<[Track]>,
    pub set_number: u32,
    pub tracks_played_in_set: usize,
    pub error: Option<AppError>,
    /// The request the DJ is on, if any.
    pub ask: Option<DjAsk>,
}

impl DjView {
    pub fn is_active(&self) -> bool {
        self.phase != DjPhase::Idle
    }
}

#[derive(Debug, Clone)]
pub enum DjCmd {
    Start,
    Stop,
    SwitchVibe(Option<DjVibe>),
    /// A request in the listener's words («rock anni 80 per correre»): the next sets answer it. A text with
    /// nothing to look for does nothing.
    Ask(String),
    SetVoice(DjVoice),
    ToggleMute,
    NextSet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Timer {
    VoicePoll,
    /// The speech did not arrive in time: the held track is released.
    SpeakDeadline,
}

#[derive(Debug)]
pub(crate) enum Job {
    Speak {
        api: Result<ApiClient, AppError>,
        session: Option<Session>,
        text: String,
        voice: DjVoice,
        ticket: u64,
    },
    /// Looks for the tracks of a request; `known` are those of the listener that already match.
    Find { api: Result<ApiClient, AppError>, request: DjRequest, known: Vec<Track>, seed: u64, ticket: u64 },
}

#[derive(Debug)]
pub(crate) enum Done {
    Found { ticket: u64, result: Result<Vec<Track>, AppError> },
    Spoken { ticket: u64, result: Result<Vec<u8>, AppError> },
}

impl Job {
    pub(crate) async fn run(self) -> Done {
        match self {
            Self::Speak { api, session, text, voice, ticket } => {
                let result = async {
                    let api = api?;
                    let token = match session {
                        Some(session) => session.bearer().await.ok(),
                        None => None,
                    };
                    api.dj_speak(token.as_deref(), &text, voice.as_str()).await
                }
                .await;
                Done::Spoken { ticket, result }
            }
            Self::Find { api, request, known, seed, ticket } => {
                let result = match api {
                    Ok(api) => find_tracks(&api, &request, known, seed).await,
                    Err(err) => Err(err),
                };
                Done::Found { ticket, result }
            }
        }
    }

    pub(crate) fn lost(&self) -> Done {
        match self {
            Self::Speak { ticket, .. } => Done::Spoken { ticket: *ticket, result: Err(AppError::Network) },
            Self::Find { ticket, .. } => Done::Found { ticket: *ticket, result: Err(AppError::Network) },
        }
    }
}

/// The tracks of a request: what the listener has, then the server's catalogue, then the official one (a
/// playlist for a genre or a period, the songs for a name), whose tracks the server must bring in first.
/// An error only if nothing was found because of it.
async fn find_tracks(
    api: &ApiClient,
    request: &DjRequest,
    known: Vec<Track>,
    seed: u64,
) -> Result<Vec<Track>, AppError> {
    let started = tokio::time::Instant::now();
    let mut found = known;
    let mut failure = None;
    let add = |found: &mut Vec<Track>, tracks: Vec<Track>| {
        for track in tracks {
            if found.len() < REQUEST_TRACKS && !found.iter().any(|t| t.id == track.id) {
                found.push(track);
            }
        }
    };
    // A theme is not searched by title («rock» finds the songs called «rock», not rock songs).
    if !request.is_theme() {
        for query in request.queries() {
            match api.search(&query).await {
                Ok(results) => {
                    let tracks = results.tracks.into_iter().filter(|t| request.in_years(t)).collect();
                    add(&mut found, tracks);
                }
                Err(err) => failure = Some(err),
            }
        }
    }
    if found.len() < SET_QUEUE_SIZE {
        let mut wanted: Vec<SourceItem> = Vec::new();
        for query in request.queries() {
            match again_if_busy(|| api.meta_search(&query)).await {
                Ok(results) if request.is_theme() => {
                    match again_if_busy(|| first_playlist(api, &results.lists)).await {
                        Ok(mut items) => {
                            taste::shuffle(&mut items, seed);
                            wanted = items;
                        }
                        Err(err) => failure = Some(err),
                    }
                    if wanted.is_empty() {
                        wanted.extend(results.tracks);
                    }
                }
                Ok(results) => wanted.extend(results.tracks),
                Err(err) => failure = Some(err),
            }
        }
        let mut seen = HashSet::new();
        wanted.retain(|item| seen.insert(item.id.clone()));
        wanted.truncate(REQUEST_IMPORTS);
        for batch in wanted.chunks(REQUEST_IMPORTS_AT_ONCE) {
            let left = REQUEST_BUDGET.saturating_sub(started.elapsed());
            if found.len() >= SET_QUEUE_SIZE || left.is_zero() {
                break;
            }
            let imports = batch
                .iter()
                .map(|item| again_if_busy(|| api.import_source(item.source, &item.id, false)))
                .map(|import| tokio::time::timeout(left, import));
            for import in futures_util::future::join_all(imports).await {
                match import {
                    Ok(Ok(imported)) => {
                        let tracks = imported.tracks.into_iter().filter(|t| {
                            // The playlist answered for the period: only the original date can contradict it, the
                            // other one is often a reissue's («Cambodia», 1981, comes as 1992).
                            request.in_years(t) || (request.is_theme() && t.original_released_on.is_none())
                        });
                        add(&mut found, tracks.collect());
                    }
                    Ok(Err(err)) => failure = Some(err),
                    Err(_) => failure = Some(AppError::Timeout),
                }
            }
        }
    }
    match failure {
        Some(err) if found.is_empty() && !err.is_not_found() => Err(err),
        _ => Ok(found),
    }
}

/// The tracks of the first playlist that opens and has any: some of the catalogue's do not, and the next one is as
/// good. The error is the last one met; no playlist at all is an empty list.
async fn first_playlist(api: &ApiClient, lists: &[SourcePlaylist]) -> Result<Vec<SourceItem>, AppError> {
    let mut failure = None;
    for list in lists.iter().filter(|list| list.kind == "playlist").take(REQUEST_PLAYLISTS) {
        match api.source_playlist(list.source, &list.id).await {
            Ok(page) if page.items.is_empty() => {}
            Ok(page) => return Ok(page.items),
            Err(err) => failure = Some(err),
        }
    }
    failure.map_or(Ok(Vec::new()), Err)
}

/// Asks once more, after a pause, when the server says the catalogue behind it does not answer.
async fn again_if_busy<T, F>(ask: impl Fn() -> F) -> Result<T, AppError>
where
    F: Future<Output = Result<T, AppError>>,
{
    match ask().await {
        Err(AppError::Api { code, .. }) if code == "upstream_unavailable" => {
            tokio::time::sleep(REQUEST_PAUSE).await;
            ask().await
        }
        answer => answer,
    }
}

/// The listener's own tracks a request already matches: no search is needed for them. Pure.
fn known_tracks(request: &DjRequest, library: &LibraryView, downloads: &DownloadsView) -> Vec<Track> {
    let excluded = library.excluded_taste_ids();
    let mut found: Vec<Track> = Vec::new();
    let all = library
        .stats
        .iter()
        .map(|s| &s.track)
        .chain(library.liked.iter())
        .chain(library.recent.iter())
        .chain(library.playlists.iter().flat_map(|p| p.tracks.iter()))
        .chain(library.feed_source.as_deref().unwrap_or(&[]))
        .chain(downloads.saved.iter().map(|s| &s.track));
    for track in all {
        if found.len() >= REQUEST_TRACKS {
            break;
        }
        if !excluded.contains(&track.id) && !found.iter().any(|t| t.id == track.id) && request.matches(track)
        {
            found.push(track.clone());
        }
    }
    found
}

/// Moves the first track of each artist ahead of the others, keeping the order: a set of five does not stay on
/// one artist while there are others. Pure.
fn vary_artists(tracks: Vec<Track>) -> Vec<Track> {
    let mut heard = HashSet::new();
    let (mut first, again): (Vec<Track>, Vec<Track>) =
        tracks.into_iter().partition(|track| heard.insert(track.artist.id));
    first.extend(again);
    first
}

/// Selects 4-5 tracks matching `vibe` from library stats, liked, recent, catalog pool, and offline tracks.
pub fn build_dj_set(
    vibe: DjVibe,
    library: &LibraryView,
    downloads: &DownloadsView,
    recently_played: &HashSet<Uuid>,
    seed: u64,
    hour: u8,
) -> Vec<Track> {
    let effective = vibe.resolve(hour);
    let excluded = library.excluded_taste_ids();
    let pool = library.feed_source.as_deref().unwrap_or(&[]);
    let mixes = build_personal_mixes_from_excluding(
        &library.stats,
        &library.recent,
        &library.liked,
        &library.followed,
        pool,
        &excluded,
        seed,
    );

    let target_kind = match effective {
        DjVibe::Energia => Some(MixKind::Energy),
        DjVibe::Notturno => Some(MixKind::Night),
        DjVibe::Classici => Some(MixKind::Classics),
        DjVibe::Scoperta => Some(MixKind::Discovery),
        DjVibe::Focus | DjVibe::Auto => Some(MixKind::Daily),
    };

    let mut candidates: Vec<Track> = Vec::new();
    if let Some(kind) = target_kind
        && let Some(mix) = mixes.iter().find(|m| m.kind == kind)
    {
        candidates.extend(mix.tracks.iter().cloned());
    }
    // Fallback / top-up across all available sources (never picking taste-excluded tracks).
    for track in library
        .stats
        .iter()
        .map(|s| &s.track)
        .chain(library.liked.iter())
        .chain(library.recent.iter())
        .chain(pool.iter())
        .chain(downloads.saved.iter().map(|s| &s.track))
    {
        if !excluded.contains(&track.id) && !candidates.iter().any(|t| t.id == track.id) {
            candidates.push(track.clone());
        }
    }

    let mut fresh: Vec<Track> =
        candidates.iter().filter(|t| !recently_played.contains(&t.id)).cloned().collect();
    taste::shuffle(&mut fresh, seed.wrapping_add(7));
    let mut fresh = vary_artists(fresh);
    if fresh.len() < SET_QUEUE_SIZE {
        let mut rest: Vec<Track> =
            candidates.into_iter().filter(|t| !fresh.iter().any(|f| f.id == t.id)).collect();
        taste::shuffle(&mut rest, seed.wrapping_add(19));
        fresh.extend(rest);
    }
    fresh.truncate(SET_QUEUE_SIZE);
    fresh
}

/// What a set will say and play, before it starts.
#[derive(Debug)]
struct Plan {
    tracks: Vec<Track>,
    script: String,
    vibe: DjVibe,
    number: u32,
}

/// Where the speech of a set is.
#[derive(Debug)]
enum Speech {
    /// Asked for, not here yet: the job has this ticket.
    Pending(u64),
    Ready(Vec<u8>),
    Failed,
}

/// The next set, built and its speech asked for while the last track of the current one plays.
#[derive(Debug)]
struct Prefetch {
    plan: Plan,
    voice: DjVoice,
    speech: Speech,
}

#[derive(Debug)]
pub(crate) struct Dj {
    pub(crate) view: Arc<DjView>,
    api: Result<ApiClient, AppError>,
    server: Option<String>,
    seed: u64,
    unix: u64,
    /// The listener's clock from UTC, in seconds.
    offset: i64,
    origin: Option<Instant>,
    /// The last ticket handed to a speech job: each job has its own, and a reply with another ticket than
    /// the one expected is a superseded one.
    ticket: u64,
    /// The speech the current set waits for (`Preparing`).
    waiting_for: Option<u64>,
    /// The request being looked for and the ticket of its search.
    asking: Option<(u64, DjRequest)>,
    /// The tracks found for the request the DJ is on that have not been in a set yet.
    asked: Vec<Track>,
    /// The name of that request, as the DJ says it.
    asked_as: Option<String>,
    deadline_armed: bool,
    /// The next set, ready ahead of time.
    prefetch: Option<Prefetch>,
    /// The first track of the set, held silent while it speaks: if the listener moves away from it the
    /// speech is cut.
    held_track: Option<Uuid>,
    /// The track after which the DJ asked playback to stop (`PlaybackCmd::StopAfter`): only a stop there
    /// moves to the next set, not a sleep timer or the end of the queue.
    armed_stop: Option<Uuid>,
    voice_polling: bool,
    playback_out: Vec<PlaybackCmd>,
    played_ids: HashSet<Uuid>,
    last_started_seq: u64,
    last_track_id: Option<Uuid>,
    awaiting_set_start: bool,
}

impl Default for Dj {
    fn default() -> Self {
        Self::new(None, 1, 0, 0)
    }
}

impl Dj {
    /// `unix` and `offset`: the system time and the listener's distance from UTC, in seconds.
    pub(crate) fn new(server: Option<String>, seed: u64, unix: u64, offset: i64) -> Self {
        Self {
            view: Arc::new(DjView::default()),
            api: ApiClient::new(&config::api_url(server.as_deref())),
            server,
            seed,
            unix,
            offset,
            origin: None,
            ticket: 0,
            waiting_for: None,
            asking: None,
            asked: Vec::new(),
            asked_as: None,
            deadline_armed: false,
            prefetch: None,
            held_track: None,
            armed_stop: None,
            voice_polling: false,
            playback_out: Vec::new(),
            played_ids: HashSet::new(),
            last_started_seq: 0,
            last_track_id: None,
            awaiting_set_start: false,
        }
    }

    fn view_mut(&mut self) -> &mut DjView {
        Arc::make_mut(&mut self.view)
    }

    pub(crate) fn set_server(&mut self, server: &Option<String>) {
        if self.server != *server {
            self.server.clone_from(server);
            self.api = ApiClient::new(&config::api_url(server.as_deref()));
        }
    }

    pub(crate) fn take_playback(&mut self) -> Vec<PlaybackCmd> {
        std::mem::take(&mut self.playback_out)
    }

    fn current_hour(&self, now: Instant) -> u8 {
        let elapsed = self.origin.map_or(0, |o| now.saturating_duration_since(o).as_secs());
        let secs = self.unix.saturating_add(elapsed).saturating_add_signed(self.offset);
        ((secs % 86_400) / 3600) as u8
    }

    fn next_seed(&mut self) -> u64 {
        let mut z = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        self.seed = z ^ (z >> 31);
        self.seed
    }
}

/// Shared context passed from `CoreState` into `Dj`.
pub(crate) struct DjContext<'a> {
    pub(crate) library: &'a LibraryView,
    pub(crate) downloads: &'a DownloadsView,
    pub(crate) display_name: Option<&'a str>,
    pub(crate) session: Option<Session>,
}

impl Dj {
    pub(crate) fn apply(
        &mut self,
        command: DjCmd,
        ctx: DjContext<'_>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        self.origin.get_or_insert(now);
        match command {
            DjCmd::Start => self.start_fresh(&ctx, now, effects),
            DjCmd::Stop => self.stop(effects),
            DjCmd::Ask(text) => self.ask(&text, &ctx, now, effects),
            DjCmd::SwitchVibe(next_vibe) => {
                let vibe = next_vibe.unwrap_or_else(|| self.view.vibe.next());
                if self.view.vibe != vibe {
                    self.view_mut().vibe = vibe;
                }
                self.forget_request();
                self.start_fresh(&ctx, now, effects);
            }
            DjCmd::SetVoice(voice) => {
                if self.view.voice != voice {
                    self.view_mut().voice = voice;
                }
            }
            DjCmd::ToggleMute => {
                let muted = !self.view.muted;
                self.view_mut().muted = muted;
                // Muted while the song waits or the voice speaks: the music starts now.
                if muted && matches!(self.view.phase, DjPhase::Preparing | DjPhase::Speaking) {
                    self.give_way_to_music(effects);
                }
            }
            DjCmd::NextSet => {
                if self.view.vibe == DjVibe::Auto && self.view.is_active() {
                    let next = self.view.effective_vibe.next();
                    let next = if next == DjVibe::Auto { DjVibe::Energia } else { next };
                    self.view_mut().effective_vibe = next;
                }
                self.start_fresh(&ctx, now, effects);
            }
        }
    }

    /// Something asked in words. A mood changes the vibe; a name, a genre or a period is looked for while the
    /// music goes on, and the sets that follow answer it.
    fn ask(&mut self, text: &str, ctx: &DjContext<'_>, now: Instant, effects: &mut Vec<Effect>) {
        let Some(request) = DjRequest::parse(text) else { return };
        self.forget_request();
        if let Some(vibe) = request.vibe {
            self.view_mut().vibe = vibe;
        }
        if request.is_mood_only() {
            self.start_fresh(ctx, now, effects);
            return;
        }
        let known = known_tracks(&request, ctx.library, ctx.downloads);
        self.view_mut().ask = Some(DjAsk { text: request.text.clone(), state: DjAskState::Searching });
        self.ticket += 1;
        self.asking = Some((self.ticket, request.clone()));
        if known.len() >= SET_QUEUE_SIZE {
            self.found(self.ticket, Ok(known), ctx, now, effects);
            return;
        }
        let seed = self.next_seed();
        effects.push(Effect::Run(effect::Job::Dj(Job::Find {
            api: self.api.clone(),
            request,
            known,
            seed,
            ticket: self.ticket,
        })));
    }

    /// The search of a request has ended. The answer of a superseded one is ignored.
    fn found(
        &mut self,
        ticket: u64,
        result: Result<Vec<Track>, AppError>,
        ctx: &DjContext<'_>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        let Some((_, request)) = self.asking.take_if(|(asked, _)| *asked == ticket) else { return };
        let state = match result {
            Ok(tracks) if tracks.is_empty() => DjAskState::NotFound,
            Ok(tracks) => {
                self.asked = tracks;
                self.asked_as = Some(request.spoken());
                DjAskState::Playing
            }
            Err(err) => DjAskState::Failed(err),
        };
        let playing = state == DjAskState::Playing;
        self.view_mut().ask = Some(DjAsk { text: request.text, state });
        if playing {
            self.start_fresh(ctx, now, effects);
        }
    }

    /// The DJ goes back to choosing alone.
    fn forget_request(&mut self) {
        self.asking = None;
        self.asked.clear();
        self.asked_as = None;
        if self.view.ask.is_some() {
            self.view_mut().ask = None;
        }
    }

    /// The tracks of the next set: those of the request while there are any, completed with the listener's
    /// music in the same mood.
    fn choose(&mut self, vibe: DjVibe, ctx: &DjContext<'_>, seed: u64, hour: u8) -> Vec<Track> {
        let mut tracks: Vec<Track> = self.asked.drain(..self.asked.len().min(SET_QUEUE_SIZE)).collect();
        if tracks.len() < SET_QUEUE_SIZE {
            let own = build_dj_set(vibe, ctx.library, ctx.downloads, &self.played_ids, seed, hour);
            for track in own {
                if tracks.len() < SET_QUEUE_SIZE && !tracks.iter().any(|t| t.id == track.id) {
                    tracks.push(track);
                }
            }
        }
        tracks
    }

    /// A set the listener asked for: any set prepared ahead belongs to another choice and is dropped.
    fn start_fresh(&mut self, ctx: &DjContext<'_>, now: Instant, effects: &mut Vec<Effect>) {
        self.prefetch = None;
        let Some(plan) = self.plan_set(ctx, now, None) else { return };
        self.begin_set(plan, None, ctx, effects);
    }

    /// Chooses the tracks and writes the words of the next set. `auto_vibe` is the mood an automatic
    /// transition moves to (used when the vibe is `Auto`).
    fn plan_set(&mut self, ctx: &DjContext<'_>, now: Instant, auto_vibe: Option<DjVibe>) -> Option<Plan> {
        let hour = self.current_hour(now);
        let seed = self.next_seed();
        let vibe = match (self.view.vibe, auto_vibe) {
            (DjVibe::Auto, Some(next)) => next,
            (DjVibe::Auto, None) if self.view.set_number > 0 => self.view.effective_vibe,
            (other, _) => other.resolve(hour),
        };
        let request = if self.asked.is_empty() { None } else { self.asked_as.clone() };
        if request.is_none() && self.view.ask.as_ref().is_some_and(|ask| ask.state == DjAskState::Playing) {
            // The request has given all it had.
            self.forget_request();
        }
        let tracks = self.choose(vibe, ctx, seed, hour);
        if tracks.is_empty() {
            let view = self.view_mut();
            view.error = Some(AppError::InvalidResponse);
            return None;
        }
        if self.played_ids.len() > 200 {
            self.played_ids.clear();
        }
        for track in &tracks {
            self.played_ids.insert(track.id);
        }

        let excluded = ctx.library.excluded_taste_ids();
        let top_stats = taste::top_artists_excluding(&ctx.library.stats, &excluded);
        let top_artist = top_stats.first().map(|a| (a.artist.name.as_str(), a.plays));
        let number = self.view.set_number.saturating_add(1);
        let script = generate_dj_script(&DjScriptContext {
            display_name: ctx.display_name,
            hour,
            vibe,
            voice: self.view.voice,
            set_number: number,
            top_artist,
            tracks: &tracks,
            seed,
            request: request.as_deref(),
        });
        Some(Plan { tracks, script, vibe, number })
    }

    /// Asks the server for the speech of `script`: the ticket to wait for, and the job.
    fn ask_speech(&mut self, ctx: &DjContext<'_>, script: String, effects: &mut Vec<Effect>) -> u64 {
        self.ticket += 1;
        effects.push(Effect::Run(effect::Job::Dj(Job::Speak {
            api: self.api.clone(),
            session: ctx.session.clone(),
            text: script,
            voice: self.view.voice,
            ticket: self.ticket,
        })));
        self.ticket
    }

    /// Puts the set in place. `speech` is the speech already asked for (a prefetched set), or `None` to ask now.
    fn begin_set(
        &mut self,
        plan: Plan,
        speech: Option<Speech>,
        ctx: &DjContext<'_>,
        effects: &mut Vec<Effect>,
    ) {
        let Plan { tracks, script, vibe, number } = plan;
        let set_tracks: Arc<[Track]> = Arc::from(tracks);
        let muted = self.view.muted;

        self.stop_voice_polling(effects);
        self.cancel_deadline(effects);
        self.waiting_for = None;
        effects.push(Effect::Audio(AudioOp::StopVoice));

        let view = self.view_mut();
        view.phase = DjPhase::Playing;
        view.effective_vibe = vibe;
        view.caption = Some(script.clone());
        view.set_tracks = Arc::clone(&set_tracks);
        view.set_number = number;
        view.tracks_played_in_set = 0;
        view.error = None;

        self.awaiting_set_start = true;
        self.last_track_id = set_tracks.first().map(|t| t.id);
        self.held_track = None;
        self.armed_stop = None;

        // Muted: no voice to wait for, the music starts at once.
        if muted {
            self.playback_out.push(PlaybackCmd::Play { tracks: set_tracks, start: 0 });
            return;
        }
        let speech = match speech {
            Some(speech) => speech,
            None => Speech::Pending(self.ask_speech(ctx, script, effects)),
        };
        match speech {
            // The voice failed (or already failed ahead): no reason to wait.
            Speech::Failed => self.playback_out.push(PlaybackCmd::Play { tracks: set_tracks, start: 0 }),
            Speech::Ready(bytes) => {
                self.held_track = set_tracks.first().map(|t| t.id);
                self.playback_out.push(PlaybackCmd::PlayHeld { tracks: set_tracks, start: 0 });
                self.speak(bytes, effects);
            }
            Speech::Pending(ticket) => {
                self.held_track = set_tracks.first().map(|t| t.id);
                self.playback_out.push(PlaybackCmd::PlayHeld { tracks: set_tracks, start: 0 });
                self.waiting_for = Some(ticket);
                self.view_mut().phase = DjPhase::Preparing;
                self.deadline_armed = true;
                effects
                    .push(Effect::Timer { key: TimerKey::Dj(Timer::SpeakDeadline), after: SPEAK_DEADLINE });
            }
        }
    }

    /// The voice starts; the held song stays silent until it ends.
    fn speak(&mut self, bytes: Vec<u8>, effects: &mut Vec<Effect>) {
        self.view_mut().phase = DjPhase::Speaking;
        effects.push(Effect::Audio(AudioOp::PlayVoice(bytes)));
        self.start_voice_polling(effects);
        self.cancel_deadline(effects);
        self.deadline_armed = true;
        effects.push(Effect::Timer { key: TimerKey::Dj(Timer::SpeakDeadline), after: VOICE_LIMIT });
    }

    /// The song may start: the voice is over, or there will be none.
    fn release_music(&mut self, effects: &mut Vec<Effect>) {
        self.stop_voice_polling(effects);
        self.cancel_deadline(effects);
        self.waiting_for = None;
        self.held_track = None;
        self.playback_out.push(PlaybackCmd::Release);
        self.view_mut().phase = DjPhase::Playing;
    }

    /// The listener wants music now (muted the DJ, skipped, pressed play): the voice is cut and the song goes.
    fn give_way_to_music(&mut self, effects: &mut Vec<Effect>) {
        effects.push(Effect::Audio(AudioOp::StopVoice));
        self.release_music(effects);
    }

    fn stop(&mut self, effects: &mut Vec<Effect>) {
        self.forget_request();
        if !self.view.is_active() {
            return;
        }
        self.ticket += 1;
        self.awaiting_set_start = false;
        self.last_track_id = None;
        self.prefetch = None;
        self.stop_voice_polling(effects);
        self.cancel_deadline(effects);
        self.waiting_for = None;
        self.held_track = None;
        self.armed_stop = None;
        effects.push(Effect::Audio(AudioOp::StopVoice));
        // The DJ goes, the music stays: a song held for the voice starts, and the stop mark is lifted.
        self.playback_out.push(PlaybackCmd::Release);
        self.playback_out.push(PlaybackCmd::StopAfter(None));
        let view = self.view_mut();
        view.phase = DjPhase::Idle;
        view.caption = None;
        view.tracks_played_in_set = 0;
        view.error = None;
    }

    fn start_voice_polling(&mut self, effects: &mut Vec<Effect>) {
        if !self.voice_polling {
            self.voice_polling = true;
            effects.push(Effect::Timer { key: TimerKey::Dj(Timer::VoicePoll), after: VOICE_POLL });
        }
    }

    fn stop_voice_polling(&mut self, effects: &mut Vec<Effect>) {
        if self.voice_polling {
            self.voice_polling = false;
            effects.push(Effect::CancelTimer(TimerKey::Dj(Timer::VoicePoll)));
        }
    }

    fn cancel_deadline(&mut self, effects: &mut Vec<Effect>) {
        if self.deadline_armed {
            self.deadline_armed = false;
            effects.push(Effect::CancelTimer(TimerKey::Dj(Timer::SpeakDeadline)));
        }
    }

    pub(crate) fn fire(&mut self, timer: Timer, _now: Instant, effects: &mut Vec<Effect>) {
        match timer {
            Timer::VoicePoll => {
                self.voice_polling = false;
                if self.view.phase == DjPhase::Speaking {
                    effects.push(Effect::Audio(AudioOp::PollVoice));
                    self.start_voice_polling(effects);
                }
            }
            Timer::SpeakDeadline => {
                self.deadline_armed = false;
                match self.view.phase {
                    // The voice is late: the music starts, and the speech, if it comes, is not played over it.
                    DjPhase::Preparing => self.release_music(effects),
                    // The voice has been playing too long (a stalled output): it is cut and the music goes.
                    DjPhase::Speaking => self.give_way_to_music(effects),
                    DjPhase::Idle | DjPhase::Playing => {}
                }
            }
        }
    }

    pub(crate) fn voice_started(&mut self, result: Result<(), AppError>, effects: &mut Vec<Effect>) {
        if self.view.phase != DjPhase::Speaking {
            return;
        }
        if result.is_err() {
            self.release_music(effects);
        }
    }

    pub(crate) fn voice_playing(&mut self, playing: bool, effects: &mut Vec<Effect>) {
        if self.view.phase != DjPhase::Speaking {
            return;
        }
        if !playing {
            self.release_music(effects);
        }
    }

    pub(crate) fn done(&mut self, done: Done, ctx: DjContext<'_>, now: Instant, effects: &mut Vec<Effect>) {
        match done {
            Done::Found { ticket, result } => self.found(ticket, result, &ctx, now, effects),
            Done::Spoken { ticket, result } => {
                if self.waiting_for == Some(ticket) {
                    self.waiting_for = None;
                    if self.view.phase != DjPhase::Preparing || self.view.muted {
                        return;
                    }
                    self.cancel_deadline(effects);
                    match result {
                        Ok(bytes) => self.speak(bytes, effects),
                        // Graceful fallback: keep the caption visible and let the music start.
                        Err(_) => self.release_music(effects),
                    }
                } else if let Some(next) = self.prefetch.as_mut()
                    && matches!(next.speech, Speech::Pending(pending) if pending == ticket)
                {
                    next.speech = match result {
                        Ok(bytes) => Speech::Ready(bytes),
                        Err(_) => Speech::Failed,
                    };
                }
            }
        }
    }

    /// Observes playback transitions: counts the tracks played in the current set, keeps the song out
    /// from under the voice, prepares the next set while the last track plays, and moves to it when the set
    /// is done.
    pub(crate) fn observe_playback(
        &mut self,
        playback: &PlaybackView,
        ctx: &DjContext<'_>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if !self.view.is_active() {
            self.last_started_seq = playback.started;
            return;
        }
        let current_id = playback.queue.current().map(|t| t.id);
        let in_set = current_id.is_some_and(|id| self.view.set_tracks.iter().any(|t| t.id == id));

        if !self.awaiting_set_start && current_id.is_some() && !in_set {
            // Listener manually started an unrelated queue outside the DJ set.
            self.stop(effects);
            self.last_started_seq = playback.started;
            return;
        }

        if self.awaiting_set_start {
            if in_set {
                self.awaiting_set_start = false;
            }
            if playback.started != self.last_started_seq {
                self.last_started_seq = playback.started;
                if in_set {
                    self.view_mut().tracks_played_in_set = 1;
                    self.last_track_id = current_id;
                }
            }
            return;
        }

        // Another track, or play pressed, while the song waits for the voice: the listener wants the music.
        if matches!(self.view.phase, DjPhase::Preparing | DjPhase::Speaking)
            && (current_id != self.held_track || playback.state == PlaybackState::Playing)
        {
            self.give_way_to_music(effects);
        }

        // Playback stopped where the DJ asked: the next set takes over. A stop anywhere else (a sleep timer,
        // the end of the queue) is the listener's silence and is left alone.
        if playback.state == PlaybackState::Stopped
            && self.armed_stop.is_some()
            && current_id == self.armed_stop
        {
            self.armed_stop = None;
            self.advance_auto_set(ctx, now, effects);
            return;
        }

        if playback.started != self.last_started_seq {
            self.last_started_seq = playback.started;
            if in_set {
                let next_count = if self.last_track_id != current_id {
                    self.last_track_id = current_id;
                    self.view.tracks_played_in_set.saturating_add(1)
                } else {
                    self.view.tracks_played_in_set.max(1)
                };
                self.view_mut().tracks_played_in_set = next_count;
                if next_count > TRACKS_PER_SET {
                    self.advance_auto_set(ctx, now, effects);
                } else if next_count == TRACKS_PER_SET {
                    self.prepare_transition(current_id, ctx, now, effects);
                }
            }
        }
    }

    /// The last track of the set has started: playback will stop when it ends, and the next set (tracks,
    /// words and voice) is made ready meanwhile, so the change is instant.
    fn prepare_transition(
        &mut self,
        last: Option<Uuid>,
        ctx: &DjContext<'_>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if self.prefetch.is_none() {
            let next_vibe = self.next_auto_vibe();
            let voice = self.view.voice;
            // No next set to move to: the queue carries on (the set's lead-in track) instead of stopping.
            let Some(plan) = self.plan_set(ctx, now, Some(next_vibe)) else { return };
            // Muted, the set starts without a voice (`begin_set` does not look at the speech).
            let speech = if self.view.muted {
                Speech::Failed
            } else {
                Speech::Pending(self.ask_speech(ctx, plan.script.clone(), effects))
            };
            self.prefetch = Some(Prefetch { plan, voice, speech });
        }
        self.armed_stop = last;
        self.playback_out.push(PlaybackCmd::StopAfter(last));
    }

    fn next_auto_vibe(&self) -> DjVibe {
        let next = self.view.effective_vibe.next();
        if next == DjVibe::Auto { DjVibe::Energia } else { next }
    }

    fn advance_auto_set(&mut self, ctx: &DjContext<'_>, now: Instant, effects: &mut Vec<Effect>) {
        let next_vibe = self.next_auto_vibe();
        match self.prefetch.take() {
            // The set made ready ahead, as long as the listener has not changed the voice since.
            Some(next) if next.voice == self.view.voice => {
                self.begin_set(next.plan, Some(next.speech), ctx, effects);
            }
            _ => {
                if let Some(plan) = self.plan_set(ctx, now, Some(next_vibe)) {
                    self.begin_set(plan, None, ctx, effects);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;
    use crate::api::models::fixtures::track;
    use crate::config::PlayStat;
    use crate::player::Queue;

    fn sample_library() -> LibraryView {
        let mut tracks: Vec<Track> = (1..=14).map(track).collect();
        for (ix, item) in tracks.iter_mut().enumerate() {
            item.artist = ArtistRef::new(Uuid::from_u128(50 + ix as u128), format!("Artista {}", ix + 1));
            item.duration_ms = 200_000;
        }
        LibraryView {
            stats: vec![PlayStat { track: tracks[0].clone(), plays: 12, last_played: 1_700_000_000 }].into(),
            feed_source: Some(Arc::from(tracks)),
            ..LibraryView::default()
        }
    }

    fn meta_track(id: u64) -> serde_json::Value {
        serde_json::json!({ "id": id, "title": "T", "artist": { "name": "A" }, "duration_ms": 1000 })
    }

    fn resolved(item: &Track) -> String {
        serde_json::json!({ "album": null, "tracks": [item] }).to_string()
    }

    /// A theme is taken from a playlist of the official catalogue, whose tracks the server brings in; the
    /// server is never searched for songs *called* like the theme.
    #[tokio::test]
    async fn a_theme_is_played_from_an_official_playlist() {
        let playlist = serde_json::json!({
            "tracks": [], "artists": [], "albums": [],
            // The first does not open (as some of the live catalogue's): the second is played.
            "playlists": [{ "id": 8, "title": "Jazz", "owner": "D" }, { "id": 9, "title": "Jazz", "owner": "D" }],
        });
        let page = serde_json::json!({
            "playlist": { "id": 9, "title": "Jazz", "owner": "D" },
            "tracks": [meta_track(101), meta_track(102)],
        });
        let backend = crate::testing::fake_backend::start_routes(vec![
            ("GET /v1/meta/search", playlist.to_string()),
            ("GET /v1/meta/playlists/9", page.to_string()),
            ("POST /v1/meta/tracks/101/resolve", resolved(&track(1))),
            ("POST /v1/meta/tracks/102/resolve", resolved(&track(2))),
        ])
        .await;
        let api = ApiClient::new(&backend.url).unwrap();
        let request = DjRequest::parse("jazz").unwrap();
        assert!(request.is_theme());
        let mut found: Vec<Uuid> =
            find_tracks(&api, &request, Vec::new(), 7).await.unwrap().iter().map(|t| t.id).collect();
        found.sort();
        assert_eq!(found, [track(1).id, track(2).id]);
        assert_eq!(backend.count("/v1/catalog/search"), 0);
    }

    /// The songs of a decade come with the date of a reissue: the playlist is believed, unless the original date
    /// says otherwise.
    #[tokio::test]
    async fn a_decade_keeps_the_songs_dated_by_a_reissue() {
        let search = serde_json::json!({
            "tracks": [], "artists": [], "albums": [],
            "playlists": [{ "id": 9, "title": "Rock 80s", "owner": "D" }],
        });
        let page = serde_json::json!({
            "playlist": { "id": 9, "title": "Rock 80s", "owner": "D" },
            "tracks": [meta_track(101), meta_track(102)],
        });
        let dated = |n: u128, original: Option<&str>| {
            let mut song = track(n);
            song.released_on = Some("1992-09-21".into());
            song.original_released_on = original.map(Into::into);
            resolved(&song)
        };
        let backend = crate::testing::fake_backend::start_routes(vec![
            ("GET /v1/meta/search", search.to_string()),
            ("GET /v1/meta/playlists/9", page.to_string()),
            ("POST /v1/meta/tracks/101/resolve", dated(1, None)),
            ("POST /v1/meta/tracks/102/resolve", dated(2, Some("1992-09-21"))),
        ])
        .await;
        let api = ApiClient::new(&backend.url).unwrap();
        let request = DjRequest::parse("rock anni 80").unwrap();
        let found = find_tracks(&api, &request, Vec::new(), 7).await.unwrap();
        assert_eq!(found.iter().map(|t| t.id).collect::<Vec<_>>(), [track(1).id]);
    }

    /// One import that fails does not lose the others, and what the listener already has comes first.
    #[tokio::test]
    async fn a_name_keeps_what_arrives_when_an_import_fails() {
        let songs = serde_json::json!({
            "tracks": [meta_track(101), meta_track(102)], "artists": [], "albums": [], "playlists": [],
        });
        let server = serde_json::json!({ "top": null, "tracks": [track(3)], "artists": [], "albums": [] });
        let backend = crate::testing::fake_backend::start_routes(vec![
            ("GET /v1/catalog/search", server.to_string()),
            ("GET /v1/meta/search", songs.to_string()),
            ("POST /v1/meta/tracks/102/resolve", resolved(&track(2))),
        ])
        .await;
        let api = ApiClient::new(&backend.url).unwrap();
        let request = DjRequest::parse("Marea Kuroi").unwrap();
        assert!(!request.is_theme());
        let found = find_tracks(&api, &request, vec![track(9)], 7).await.unwrap();
        assert_eq!(found.iter().map(|t| t.id).collect::<Vec<_>>(), [track(9).id, track(3).id, track(2).id]);
    }

    /// A catalogue that is busy is asked once more; any other failure is final at once.
    #[tokio::test]
    async fn a_busy_catalogue_is_asked_once_more() {
        tokio::time::pause();
        let failure = |code: &str| AppError::Api { status: 503, code: code.into(), message: String::new() };
        for (code, wanted) in [("upstream_unavailable", 2), ("not_found", 1)] {
            let asked = std::cell::Cell::new(0);
            let answer: Result<(), _> = again_if_busy(|| {
                asked.set(asked.get() + 1);
                std::future::ready(Err(failure(code)))
            })
            .await;
            assert!(answer.is_err());
            assert_eq!(asked.get(), wanted, "{code}");
        }
    }

    /// Without a server the request fails as a network error, not as «niente trovato».
    #[tokio::test]
    async fn a_request_without_a_server_says_so() {
        let backend = crate::testing::fake_backend::start_routes(Vec::new()).await;
        backend.stop();
        tokio::task::yield_now().await;
        let api = ApiClient::new(&backend.url).unwrap();
        assert!(find_tracks(&api, &DjRequest::parse("jazz").unwrap(), Vec::new(), 7).await.is_err());
    }

    struct Rig {
        dj: Dj,
        library: LibraryView,
        downloads: DownloadsView,
        now: Instant,
        effects: Vec<Effect>,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                dj: Dj::new(None, 7, 1_700_000_000, 0),
                library: sample_library(),
                downloads: DownloadsView::default(),
                now: Instant::now(),
                effects: Vec::new(),
            }
        }

        fn command(&mut self, command: DjCmd) {
            self.effects.clear();
            let ctx = DjContext {
                library: &self.library,
                downloads: &self.downloads,
                display_name: Some("Marco"),
                session: None,
            };
            self.dj.apply(command, ctx, self.now, &mut self.effects);
        }

        fn observe(&mut self, playback: &PlaybackView) {
            self.effects.clear();
            let ctx = DjContext {
                library: &self.library,
                downloads: &self.downloads,
                display_name: Some("Marco"),
                session: None,
            };
            self.dj.observe_playback(playback, &ctx, self.now, &mut self.effects);
        }

        fn done(&mut self, done: Done) {
            self.effects.clear();
            let ctx = DjContext {
                library: &self.library,
                downloads: &self.downloads,
                display_name: Some("Marco"),
                session: None,
            };
            self.dj.done(done, ctx, self.now, &mut self.effects);
        }

        fn spoken(&mut self, ticket: u64, result: Result<Vec<u8>, AppError>) {
            self.done(Done::Spoken { ticket, result });
        }

        fn ask(&mut self, text: &str) -> Option<u64> {
            self.command(DjCmd::Ask(text.to_owned()));
            self.effects.iter().find_map(|e| match e {
                Effect::Run(effect::Job::Dj(Job::Find { ticket, .. })) => Some(*ticket),
                _ => None,
            })
        }

        fn ask_state(&self) -> Option<DjAskState> {
            self.dj.view.ask.as_ref().map(|ask| ask.state.clone())
        }

        fn playing(&mut self, playing: bool) {
            self.effects.clear();
            self.dj.voice_playing(playing, &mut self.effects);
        }

        fn fire(&mut self, timer: Timer) {
            self.effects.clear();
            self.dj.fire(timer, self.now, &mut self.effects);
        }

        /// The tickets of the speech jobs asked for in the last step.
        fn speak_jobs(&self) -> Vec<u64> {
            self.effects
                .iter()
                .filter_map(|e| match e {
                    Effect::Run(effect::Job::Dj(Job::Speak { ticket, .. })) => Some(*ticket),
                    _ => None,
                })
                .collect()
        }

        fn audio(&self, wanted: impl Fn(&AudioOp) -> bool) -> bool {
            self.effects.iter().any(|e| matches!(e, Effect::Audio(op) if wanted(op)))
        }

        fn timer_armed(&self, wanted: Timer) -> bool {
            self.effects
                .iter()
                .any(|e| matches!(e, Effect::Timer { key: TimerKey::Dj(t), .. } if *t == wanted))
        }

        fn timer_cancelled(&self, wanted: Timer) -> bool {
            self.effects.iter().any(|e| matches!(e, Effect::CancelTimer(TimerKey::Dj(t)) if *t == wanted))
        }

        /// The playback commands the DJ asked for, taken.
        fn playback(&mut self) -> Vec<PlaybackCmd> {
            self.dj.take_playback()
        }

        fn set(&self) -> Arc<[Track]> {
            Arc::clone(&self.dj.view.set_tracks)
        }
    }

    fn is_held_play(cmd: &PlaybackCmd) -> bool {
        matches!(cmd, PlaybackCmd::PlayHeld { start: 0, .. })
    }

    fn is_plain_play(cmd: &PlaybackCmd) -> bool {
        matches!(cmd, PlaybackCmd::Play { start: 0, .. })
    }

    fn is_release(cmd: &PlaybackCmd) -> bool {
        matches!(cmd, PlaybackCmd::Release)
    }

    /// What the frontends see of playback with track `index` of `set` current.
    fn playback_at(set: &Arc<[Track]>, index: usize, state: PlaybackState, started: u64) -> PlaybackView {
        let mut queue = Queue::default();
        queue.replace(set.to_vec(), 0, 1);
        queue.jump(index);
        PlaybackView { state, queue: Arc::new(queue), started, ..PlaybackView::default() }
    }

    /// Starts a set and walks it through its speech until the song is released.
    fn started_and_spoken(rig: &mut Rig) {
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();
        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        rig.playing(false);
        rig.playback();
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
    }

    /// Plays tracks 1..=`count` of the current set: each one started.
    fn play_tracks(rig: &mut Rig, count: usize) {
        let set = rig.set();
        for n in 1..=count {
            rig.observe(&playback_at(&set, n - 1, PlaybackState::Playing, n as u64));
        }
    }

    #[test]
    fn the_first_track_is_held_silent_while_the_speech_is_asked_for() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        assert_eq!(rig.dj.view.phase, DjPhase::Preparing);
        assert_eq!(rig.dj.view.set_number, 1);
        assert_eq!(rig.dj.view.set_tracks.len(), SET_QUEUE_SIZE);
        assert!(rig.dj.view.caption.is_some());

        let commands = rig.playback();
        assert_eq!(commands.len(), 1);
        assert!(is_held_play(&commands[0]), "{commands:?}: the song is held, not played");
        assert_eq!(rig.speak_jobs().len(), 1);
        assert!(rig.timer_armed(Timer::SpeakDeadline), "a deadline keeps Preparing from hanging");
        assert!(!rig.audio(|op| matches!(op, AudioOp::PlayVoice(_))));
    }

    #[test]
    fn the_voice_plays_alone_and_the_song_is_released_when_it_ends() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();

        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        assert_eq!(rig.dj.view.phase, DjPhase::Speaking);
        assert!(rig.audio(|op| matches!(op, AudioOp::PlayVoice(_))));
        assert!(rig.timer_cancelled(Timer::SpeakDeadline));
        assert!(rig.dj.voice_polling);
        assert!(rig.playback().is_empty(), "the song is still held while the voice speaks");

        rig.playing(true);
        assert_eq!(rig.dj.view.phase, DjPhase::Speaking);
        assert!(rig.playback().is_empty());

        rig.playing(false);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(!rig.dj.voice_polling);
        let commands = rig.playback();
        assert!(commands.iter().any(is_release), "{commands:?}");
    }

    #[test]
    fn a_muted_dj_plays_the_music_at_once() {
        let mut rig = Rig::new();
        rig.command(DjCmd::ToggleMute);
        rig.command(DjCmd::Start);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        let commands = rig.playback();
        assert!(commands.len() == 1 && is_plain_play(&commands[0]), "{commands:?}");
        assert!(rig.speak_jobs().is_empty(), "no voice to ask for");
        assert!(!rig.timer_armed(Timer::SpeakDeadline));
    }

    #[test]
    fn a_failed_speech_releases_the_song_and_keeps_the_caption() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();
        rig.spoken(ticket, Err(AppError::Network));
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.dj.view.caption.is_some());
        assert!(rig.timer_cancelled(Timer::SpeakDeadline));
        assert!(rig.playback().iter().any(is_release));
    }

    #[test]
    fn a_late_speech_is_dropped_once_the_deadline_has_released_the_song() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();

        rig.fire(Timer::SpeakDeadline);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.playback().iter().any(is_release));

        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        assert!(!rig.audio(|op| matches!(op, AudioOp::PlayVoice(_))), "never played over the music");
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
    }

    #[test]
    fn a_voice_that_cannot_start_releases_the_song() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.spoken(ticket, Ok(vec![1]));
        rig.playback();
        rig.effects.clear();
        rig.dj.voice_started(Err(AppError::AudioDecode), &mut rig.effects);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.playback().iter().any(is_release));
    }

    #[test]
    fn muting_while_the_song_waits_or_the_voice_speaks_starts_the_music() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        rig.playback();
        rig.command(DjCmd::ToggleMute);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.playback().iter().any(is_release), "muted while preparing");
        assert!(rig.timer_cancelled(Timer::SpeakDeadline));

        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        rig.playback();
        rig.command(DjCmd::ToggleMute);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.audio(|op| matches!(op, AudioOp::StopVoice)), "the voice is cut");
        assert!(rig.playback().iter().any(is_release), "muted while speaking");
        assert!(!rig.dj.voice_polling);
    }

    #[test]
    fn stopping_the_dj_during_the_speech_frees_the_song_and_the_stop_mark() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        rig.playback();

        rig.command(DjCmd::Stop);
        assert_eq!(rig.dj.view.phase, DjPhase::Idle);
        assert!(rig.audio(|op| matches!(op, AudioOp::StopVoice)));
        let commands = rig.playback();
        assert!(commands.iter().any(is_release), "{commands:?}");
        assert!(commands.iter().any(|c| matches!(c, PlaybackCmd::StopAfter(None))));
        assert!(!rig.dj.voice_polling);
    }

    #[test]
    fn skipping_or_pressing_play_during_the_speech_cuts_the_voice() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();
        let set = rig.set();
        // Held: the first track, paused and opened.
        rig.observe(&playback_at(&set, 0, PlaybackState::Loading { track_id: set[0].id }, 0));
        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        rig.observe(&playback_at(&set, 0, PlaybackState::Paused, 1));
        assert_eq!(rig.dj.view.phase, DjPhase::Speaking, "held and paused: the voice goes on");
        rig.playback();

        rig.observe(&playback_at(&set, 1, PlaybackState::Loading { track_id: set[1].id }, 1));
        assert_eq!(rig.dj.view.phase, DjPhase::Playing, "skipped to the next track");
        assert!(rig.audio(|op| matches!(op, AudioOp::StopVoice)));
        assert!(rig.playback().iter().any(is_release));

        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();
        let set = rig.set();
        rig.observe(&playback_at(&set, 0, PlaybackState::Paused, 1));
        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        rig.observe(&playback_at(&set, 0, PlaybackState::Playing, 1));
        assert_eq!(rig.dj.view.phase, DjPhase::Playing, "play pressed on the held track");
        assert!(rig.audio(|op| matches!(op, AudioOp::StopVoice)));
    }

    #[test]
    fn the_next_set_is_made_ready_while_the_last_track_plays_and_starts_instantly() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 3);
        assert!(rig.playback().is_empty(), "nothing yet before the last track");
        assert_eq!(rig.dj.view.set_number, 1);

        // The fourth track starts: stop after it, and the next set's speech is asked for ahead.
        rig.observe(&playback_at(&first_set, 3, PlaybackState::Playing, 4));
        let jobs = rig.speak_jobs();
        assert_eq!(jobs.len(), 1, "the next speech is asked for ahead");
        let commands = rig.playback();
        assert!(
            commands.iter().any(|c| matches!(c, PlaybackCmd::StopAfter(Some(id)) if *id == first_set[3].id)),
            "{commands:?}"
        );
        assert_eq!(rig.dj.view.set_number, 1, "still the first set");
        rig.spoken(jobs[0], Ok(vec![9, 9, 9]));
        assert!(!rig.audio(|op| matches!(op, AudioOp::PlayVoice(_))), "kept until the set changes");

        // The track ends: playback stops there, and the set changes with its voice in hand.
        rig.observe(&playback_at(&first_set, 3, PlaybackState::Stopped, 4));
        assert_eq!(rig.dj.view.set_number, 2);
        assert_eq!(rig.dj.view.phase, DjPhase::Speaking, "no waiting: the speech was already here");
        assert!(rig.audio(|op| matches!(op, AudioOp::PlayVoice(_))));
        assert!(rig.speak_jobs().is_empty(), "no second request");
        let commands = rig.playback();
        assert!(commands.len() == 1 && is_held_play(&commands[0]), "{commands:?}: the new song is held");
    }

    #[test]
    fn without_a_next_set_the_last_track_is_not_stopped_and_the_music_carries_on() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 3);
        rig.playback();
        // The catalogue is gone meanwhile: no next set can be made.
        rig.library = LibraryView::default();
        rig.observe(&playback_at(&first_set, 3, PlaybackState::Playing, 4));
        let commands = rig.playback();
        assert!(!commands.iter().any(|c| matches!(c, PlaybackCmd::StopAfter(_))), "{commands:?}");
        assert_eq!(rig.dj.view.tracks_played_in_set, TRACKS_PER_SET, "the set count is kept");
    }

    #[test]
    fn a_sleep_timer_stop_does_not_start_a_new_set() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 4);
        rig.playback();
        // The sleep timer stops at the end of the fourth track and moves the queue to the fifth.
        rig.observe(&playback_at(&first_set, 4, PlaybackState::Stopped, 4));
        assert_eq!(rig.dj.view.set_number, 1, "the listener's silence is left alone");
        assert!(rig.playback().is_empty());
    }

    #[test]
    fn a_voice_that_never_ends_gives_way_to_the_music() {
        let mut rig = Rig::new();
        rig.command(DjCmd::Start);
        let ticket = rig.speak_jobs()[0];
        rig.playback();
        rig.spoken(ticket, Ok(vec![1, 2, 3]));
        assert!(rig.timer_armed(Timer::SpeakDeadline), "a limit on the voice too");
        rig.fire(Timer::SpeakDeadline);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.audio(|op| matches!(op, AudioOp::StopVoice)));
        assert!(rig.playback().iter().any(is_release));
    }

    #[test]
    fn a_next_speech_still_on_its_way_is_waited_for_within_the_deadline() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 4);
        let ticket = rig.dj.prefetch.as_ref().map(|p| match p.speech {
            Speech::Pending(t) => t,
            _ => 0,
        });
        let ticket = ticket.expect("a prefetch is pending");
        rig.playback();

        rig.observe(&playback_at(&first_set, 3, PlaybackState::Stopped, 4));
        assert_eq!(rig.dj.view.phase, DjPhase::Preparing);
        assert!(rig.timer_armed(Timer::SpeakDeadline));
        assert!(rig.speak_jobs().is_empty(), "the request already made is the one waited for");
        assert!(rig.playback().iter().any(is_held_play));

        rig.spoken(ticket, Ok(vec![5, 5]));
        assert_eq!(rig.dj.view.phase, DjPhase::Speaking);
        assert!(rig.audio(|op| matches!(op, AudioOp::PlayVoice(_))));
    }

    #[test]
    fn a_next_speech_that_failed_lets_the_new_set_play_at_once() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 4);
        let ticket = rig.dj.prefetch.as_ref().and_then(|p| match p.speech {
            Speech::Pending(t) => Some(t),
            _ => None,
        });
        rig.spoken(ticket.unwrap(), Err(AppError::Network));
        rig.playback();

        rig.observe(&playback_at(&first_set, 3, PlaybackState::Stopped, 4));
        assert_eq!(rig.dj.view.set_number, 2);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        let commands = rig.playback();
        assert!(commands.len() == 1 && is_plain_play(&commands[0]), "{commands:?}: nothing to hold for");
    }

    #[test]
    fn a_voice_changed_after_the_prefetch_asks_again_with_the_new_voice() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 4);
        rig.playback();
        rig.command(DjCmd::SetVoice(DjVoice::Isabella));

        rig.observe(&playback_at(&first_set, 3, PlaybackState::Stopped, 4));
        assert_eq!(rig.speak_jobs().len(), 1, "the prefetched voice is not the chosen one");
        assert_eq!(rig.dj.view.phase, DjPhase::Preparing);
        assert!(rig.playback().iter().any(is_held_play));
    }

    #[test]
    fn skipping_past_the_last_track_still_changes_set_with_the_prepared_speech() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let first_set = rig.set();
        play_tracks(&mut rig, 4);
        let ticket = rig.dj.prefetch.as_ref().and_then(|p| match p.speech {
            Speech::Pending(t) => Some(t),
            _ => None,
        });
        rig.spoken(ticket.unwrap(), Ok(vec![1, 2]));
        rig.playback();

        rig.observe(&playback_at(&first_set, 4, PlaybackState::Playing, 5));
        assert_eq!(rig.dj.view.set_number, 2);
        assert_eq!(rig.dj.view.phase, DjPhase::Speaking);
        assert!(rig.playback().iter().any(is_held_play));
    }

    #[test]
    fn a_muted_dj_stops_after_the_last_track_but_asks_for_no_voice() {
        let mut rig = Rig::new();
        rig.command(DjCmd::ToggleMute);
        rig.command(DjCmd::Start);
        rig.playback();
        let first_set = rig.set();
        play_tracks(&mut rig, 4);
        assert!(rig.speak_jobs().is_empty());
        assert!(rig.playback().iter().any(|c| matches!(c, PlaybackCmd::StopAfter(Some(_)))));

        rig.observe(&playback_at(&first_set, 3, PlaybackState::Stopped, 4));
        assert_eq!(rig.dj.view.set_number, 2);
        assert_eq!(rig.dj.view.phase, DjPhase::Playing);
        assert!(rig.playback().iter().any(is_plain_play));
    }

    #[test]
    fn choosing_a_vibe_by_hand_drops_the_prepared_set() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        play_tracks(&mut rig, 4);
        assert!(rig.dj.prefetch.is_some());
        rig.command(DjCmd::SwitchVibe(Some(DjVibe::Energia)));
        assert!(rig.dj.prefetch.is_none());
        assert_eq!(rig.speak_jobs().len(), 1, "a fresh speech for the fresh set");
        assert_eq!(rig.dj.view.phase, DjPhase::Preparing);
    }

    #[test]
    fn a_set_that_cannot_be_built_does_not_retry_at_every_round() {
        let mut rig = Rig::new();
        rig.library = LibraryView::default();
        rig.command(DjCmd::Start);
        assert!(rig.dj.view.error.is_some());
        assert_eq!(rig.dj.view.phase, DjPhase::Idle);
        assert!(rig.playback().is_empty());
    }

    #[test]
    fn the_hour_is_the_listeners_and_not_utc() {
        // 1_700_000_000 is 22:13 UTC.
        let hour = |offset| Dj::new(None, 7, 1_700_000_000, offset).current_hour(Instant::now());
        assert_eq!((hour(0), hour(3600), hour(2 * 3600), hour(-5 * 3600)), (22, 23, 0, 17));
    }

    #[test]
    fn a_set_does_not_stay_on_one_artist_while_there_are_others() {
        let mut tracks: Vec<Track> = (1..=5).map(track).collect();
        for (ix, item) in tracks.iter_mut().enumerate() {
            item.artist = ArtistRef::new(Uuid::from_u128([1, 1, 1, 2, 3][ix]), "x".to_owned());
        }
        let ids: Vec<u128> = vary_artists(tracks).iter().map(|t| t.id.as_u128()).collect();
        let expected: Vec<u128> = [1, 4, 5, 2, 3].map(|n| track(n).id.as_u128()).to_vec();
        assert_eq!(ids, expected);
    }

    #[test]
    fn a_request_is_looked_for_while_the_music_goes_on_and_then_leads_the_sets() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let before = rig.set();
        let ticket = rig.ask("rock anni 80").expect("a search");
        assert_eq!(rig.ask_state(), Some(DjAskState::Searching));
        assert!(rig.playback().is_empty(), "nothing is interrupted");
        assert_eq!(rig.set(), before);

        let found: Vec<Track> = (100..107).map(track).collect();
        rig.done(Done::Found { ticket, result: Ok(found.clone()) });
        assert_eq!(rig.ask_state(), Some(DjAskState::Playing));
        assert_eq!(rig.set()[..], found[..SET_QUEUE_SIZE]);
        assert!(rig.dj.view.caption.as_deref().is_some_and(|text| text.contains("rock anni 80")));
        assert!(rig.playback().iter().any(is_held_play));

        // The next set carries on with the rest, completed with the listener's music; then it is over.
        rig.command(DjCmd::NextSet);
        assert_eq!(rig.set()[..2], found[SET_QUEUE_SIZE..]);
        assert_eq!(rig.set().len(), SET_QUEUE_SIZE);
        assert_eq!(rig.ask_state(), Some(DjAskState::Playing));
        rig.command(DjCmd::NextSet);
        assert_eq!(rig.ask_state(), None);
    }

    #[test]
    fn a_mood_in_words_starts_a_set_at_once() {
        let mut rig = Rig::new();
        assert_eq!(rig.ask("qualcosa per studiare"), None, "no search");
        assert_eq!(rig.dj.view.effective_vibe, DjVibe::Focus);
        assert_eq!(rig.dj.view.phase, DjPhase::Preparing);
        rig.ask("metti");
        assert_eq!(rig.dj.view.set_number, 1, "nothing to look for: nothing happens");
    }

    #[test]
    fn an_artist_the_listener_has_needs_no_search() {
        let mut rig = Rig::new();
        let mut own: Vec<Track> = (200..206).map(track).collect();
        for item in &mut own {
            item.artist = ArtistRef::new(Uuid::from_u128(9), "Lucio Dalla".to_owned());
        }
        rig.library.liked = own.into();
        assert_eq!(rig.ask("metti Lucio Dalla"), None);
        assert_eq!(rig.ask_state(), Some(DjAskState::Playing));
        assert!(rig.set().iter().all(|t| t.artist.name == "Lucio Dalla"));
    }

    #[test]
    fn a_request_without_an_answer_says_so_and_a_superseded_one_is_ignored() {
        let mut rig = Rig::new();
        started_and_spoken(&mut rig);
        let before = rig.set();
        let ticket = rig.ask("asdfgh").expect("a search");
        rig.done(Done::Found { ticket, result: Ok(Vec::new()) });
        assert_eq!(rig.ask_state(), Some(DjAskState::NotFound));
        assert_eq!(rig.set(), before);

        let first = rig.ask("Mina").expect("a search");
        let second = rig.ask("Battisti").expect("a search");
        rig.done(Done::Found { ticket: first, result: Ok(vec![track(300)]) });
        assert_eq!(rig.ask_state(), Some(DjAskState::Searching));
        rig.done(Done::Found { ticket: second, result: Err(AppError::Network) });
        assert_eq!(rig.ask_state(), Some(DjAskState::Failed(AppError::Network)));

        let late = rig.ask("Mina").expect("a search");
        rig.command(DjCmd::Stop);
        rig.done(Done::Found { ticket: late, result: Ok(vec![track(300)]) });
        assert_eq!((rig.ask_state(), rig.dj.view.phase), (None, DjPhase::Idle), "stopped is stopped");
    }

    #[test]
    fn dj_sets_and_commentary_exclude_marked_tracks_and_playlists() {
        let mut rig = Rig::new();
        let excluded_track = track(1);
        let playlist_track = track(2);
        let playlist = crate::config::Playlist::new("Focus Noise", vec![playlist_track.clone()]);
        rig.library.playlists = vec![playlist.clone()].into();
        rig.library.excluded_taste_tracks = vec![excluded_track.id].into();
        rig.library.excluded_taste_playlists = vec![playlist.id].into();
        rig.library.stats = vec![
            taste::PlayStat { track: excluded_track.clone(), plays: 100, last_played: 1_700_000_000 },
            taste::PlayStat { track: playlist_track.clone(), plays: 80, last_played: 1_700_000_000 },
            taste::PlayStat { track: track(3), plays: 5, last_played: 1_700_000_000 },
        ]
        .into();
        let set = build_dj_set(DjVibe::Auto, &rig.library, &rig.downloads, &HashSet::new(), 7, 10);
        assert!(!set.is_empty());
        assert!(set.iter().all(|t| t.id != excluded_track.id && t.id != playlist_track.id));
    }
}
