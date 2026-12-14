//! Interactive DJ engine: builds curated 4-5 track sets by vibe, generates context-aware
//! Italian commentary referencing user name, time of day, top artists/plays, and upcoming tracks,
//! fetches neural TTS audio from `POST /v1/dj/speak`, plays it over the dedicated voice channel
//! with smooth audio ducking, and auto-transitions every 4 tracks.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::api::dj::MAX_DJ_SCRIPT_CHARS;
use crate::api::{ApiClient, Track};
use crate::auth::Session;
use crate::config;
use crate::config::taste;
use crate::effect::{self, Effect, TimerKey};
use crate::error::AppError;
use crate::mixes::{MixKind, build_personal_mixes_from};
use crate::player::PlaybackState;
use crate::state::downloads::DownloadsView;
use crate::state::library::LibraryView;
use crate::state::playback::{AudioOp, PlaybackCmd, PlaybackView};

/// Number of tracks played before the DJ automatically transitions to a fresh set + spoken intro.
pub const TRACKS_PER_SET: usize = 4;
/// Number of tracks queued per DJ set (4 main tracks + 1 lead-in buffer).
const SET_QUEUE_SIZE: usize = 5;
/// How often the DJ polls `AudioOutput::is_voice_playing` while speaking.
pub const VOICE_POLL: Duration = Duration::from_millis(250);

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
    SetVoice(DjVoice),
    ToggleMute,
    NextSet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Timer {
    VoicePoll,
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
}

#[derive(Debug)]
pub(crate) enum Done {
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
        }
    }

    pub(crate) fn lost(&self) -> Done {
        match self {
            Self::Speak { ticket, .. } => Done::Spoken { ticket: *ticket, result: Err(AppError::Network) },
        }
    }
}

/// Inputs used to craft a natural Italian DJ commentary script.
pub struct DjScriptContext<'a> {
    pub display_name: Option<&'a str>,
    pub hour: u8,
    pub vibe: DjVibe,
    pub set_number: u32,
    pub top_artist: Option<(&'a str, u32)>,
    pub tracks: &'a [Track],
}

/// Generates a context-aware Italian DJ script (`<= 500` chars) for `POST /v1/dj/speak`.
pub fn generate_dj_script(ctx: &DjScriptContext<'_>) -> String {
    let greeting = match ctx.hour {
        5..=11 => "Buongiorno",
        12..=17 => "Buon pomeriggio",
        18..=21 => "Buonasera",
        _ => "Notte fonda",
    };
    let who = ctx
        .display_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map_or_else(String::new, |name| format!(" {name}"));

    let vibe_line = match ctx.vibe {
        DjVibe::Auto | DjVibe::Focus => "teniamo il ritmo giusto per restare concentrati",
        DjVibe::Energia => "alziamo i giri con un po' di carica pura",
        DjVibe::Notturno => "ci immergiamo in atmosfere morbide e notturne",
        DjVibe::Classici => "torniamo ai tuoi brani preferiti di sempre",
        DjVibe::Scoperta => "andiamo a scoprire qualche perla fuori dal solito giro",
    };

    let stats_line = match ctx.top_artist {
        Some((artist, plays)) if plays > 0 && ctx.set_number <= 1 => {
            format!(" So che ultimamente {artist} gira parecchio con {plays} ascolti.")
        }
        _ if ctx.set_number > 1 => " Cambiamo atmosfera con un nuovo blocco.".to_owned(),
        _ => String::new(),
    };

    let tracks_line = match ctx.tracks {
        [t1, t2, t3, ..] => format!(
            " Si parte con \"{}\" di {}, poi \"{}\" e \"{}\".",
            t1.title, t1.artist.name, t2.title, t3.title
        ),
        [t1, t2] => {
            format!(" Si parte con \"{}\" di {}, seguita da \"{}\".", t1.title, t1.artist.name, t2.title)
        }
        [t1] => format!(" Partiamo subito con \"{}\" di {}.", t1.title, t1.artist.name),
        [] => String::new(),
    };

    let full = format!("{greeting}{who}, sono il tuo DJ Psytify: {vibe_line}.{stats_line}{tracks_line}");
    clip_chars(&full, MAX_DJ_SCRIPT_CHARS)
}

fn clip_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    if let Some(last_space) = clipped.rfind(' ')
        && last_space > max_chars / 2
    {
        clipped.truncate(last_space);
    }
    clipped.push('…');
    clipped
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
    let pool = library.feed_source.as_deref().unwrap_or(&[]);
    let mixes = build_personal_mixes_from(
        &library.stats,
        &library.recent,
        &library.liked,
        &library.followed,
        pool,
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
    // Fallback / top-up across all available sources.
    for track in library
        .stats
        .iter()
        .map(|s| &s.track)
        .chain(library.liked.iter())
        .chain(library.recent.iter())
        .chain(pool.iter())
        .chain(downloads.saved.iter().map(|s| &s.track))
    {
        if !candidates.iter().any(|t| t.id == track.id) {
            candidates.push(track.clone());
        }
    }

    let mut fresh: Vec<Track> =
        candidates.iter().filter(|t| !recently_played.contains(&t.id)).cloned().collect();
    taste::shuffle(&mut fresh, seed.wrapping_add(7));
    if fresh.len() < SET_QUEUE_SIZE {
        let mut rest: Vec<Track> =
            candidates.into_iter().filter(|t| !fresh.iter().any(|f| f.id == t.id)).collect();
        taste::shuffle(&mut rest, seed.wrapping_add(19));
        fresh.extend(rest);
    }
    fresh.truncate(SET_QUEUE_SIZE);
    fresh
}

#[derive(Debug)]
pub(crate) struct Dj {
    pub(crate) view: Arc<DjView>,
    api: Result<ApiClient, AppError>,
    server: Option<String>,
    seed: u64,
    unix: u64,
    origin: Option<Instant>,
    ticket: u64,
    voice_polling: bool,
    playback_out: Vec<PlaybackCmd>,
    played_ids: HashSet<Uuid>,
    last_started_seq: u64,
    last_track_id: Option<Uuid>,
    awaiting_set_start: bool,
}

impl Default for Dj {
    fn default() -> Self {
        Self::new(None, 1, 0)
    }
}

impl Dj {
    pub(crate) fn new(server: Option<String>, seed: u64, unix: u64) -> Self {
        Self {
            view: Arc::new(DjView::default()),
            api: ApiClient::new(&config::api_url(server.as_deref())),
            server,
            seed,
            unix,
            origin: None,
            ticket: 0,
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
        let secs = self.unix.saturating_add(elapsed);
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
            DjCmd::Start => self.start_set(&ctx, now, effects),
            DjCmd::Stop => self.stop(effects),
            DjCmd::SwitchVibe(next_vibe) => {
                let vibe = next_vibe.unwrap_or_else(|| self.view.vibe.next());
                if self.view.vibe != vibe {
                    self.view_mut().vibe = vibe;
                }
                self.start_set(&ctx, now, effects);
            }
            DjCmd::SetVoice(voice) => {
                if self.view.voice != voice {
                    self.view_mut().voice = voice;
                }
            }
            DjCmd::ToggleMute => {
                let muted = !self.view.muted;
                self.view_mut().muted = muted;
                if muted && self.view.phase == DjPhase::Speaking {
                    self.stop_voice_polling(effects);
                    effects.push(Effect::Audio(AudioOp::StopVoice));
                    self.view_mut().phase = DjPhase::Playing;
                }
            }
            DjCmd::NextSet => {
                if self.view.vibe == DjVibe::Auto && self.view.is_active() {
                    let next = self.view.effective_vibe.next();
                    let next = if next == DjVibe::Auto { DjVibe::Energia } else { next };
                    self.view_mut().effective_vibe = next;
                }
                self.start_set(&ctx, now, effects);
            }
        }
    }

    fn start_set(&mut self, ctx: &DjContext<'_>, now: Instant, effects: &mut Vec<Effect>) {
        let hour = self.current_hour(now);
        let seed = self.next_seed();
        let chosen_vibe = if self.view.vibe == DjVibe::Auto && self.view.set_number > 0 {
            self.view.effective_vibe
        } else {
            self.view.vibe.resolve(hour)
        };
        let tracks = build_dj_set(chosen_vibe, ctx.library, ctx.downloads, &self.played_ids, seed, hour);
        if tracks.is_empty() {
            self.view_mut().error = Some(AppError::InvalidResponse);
            return;
        }
        if self.played_ids.len() > 200 {
            self.played_ids.clear();
        }
        for track in &tracks {
            self.played_ids.insert(track.id);
        }

        let top_stats = taste::top_artists(&ctx.library.stats);
        let top_artist = top_stats.first().map(|a| (a.artist.name.as_str(), a.plays));

        let next_set_num = self.view.set_number.saturating_add(1);
        let script = generate_dj_script(&DjScriptContext {
            display_name: ctx.display_name,
            hour,
            vibe: chosen_vibe,
            set_number: next_set_num,
            top_artist,
            tracks: &tracks,
        });

        let set_tracks: Arc<[Track]> = Arc::from(tracks);
        self.ticket += 1;
        let ticket = self.ticket;
        let muted = self.view.muted;
        let voice = self.view.voice;

        self.stop_voice_polling(effects);
        effects.push(Effect::Audio(AudioOp::StopVoice));

        let view = self.view_mut();
        view.phase = if muted { DjPhase::Playing } else { DjPhase::Preparing };
        view.effective_vibe = chosen_vibe;
        view.caption = Some(script.clone());
        view.set_tracks = Arc::clone(&set_tracks);
        view.set_number = next_set_num;
        view.tracks_played_in_set = 0;
        view.error = None;

        self.awaiting_set_start = true;
        self.last_track_id = set_tracks.first().map(|t| t.id);
        self.playback_out.push(PlaybackCmd::Play { tracks: set_tracks, start: 0 });

        if !muted {
            effects.push(Effect::Run(effect::Job::Dj(Job::Speak {
                api: self.api.clone(),
                session: ctx.session.clone(),
                text: script,
                voice,
                ticket,
            })));
        }
    }

    fn stop(&mut self, effects: &mut Vec<Effect>) {
        if !self.view.is_active() {
            return;
        }
        self.ticket += 1;
        self.awaiting_set_start = false;
        self.last_track_id = None;
        self.stop_voice_polling(effects);
        effects.push(Effect::Audio(AudioOp::StopVoice));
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

    pub(crate) fn fire(&mut self, timer: Timer, _now: Instant, effects: &mut Vec<Effect>) {
        match timer {
            Timer::VoicePoll => {
                self.voice_polling = false;
                if self.view.phase == DjPhase::Speaking {
                    effects.push(Effect::Audio(AudioOp::PollVoice));
                    self.start_voice_polling(effects);
                }
            }
        }
    }

    pub(crate) fn voice_started(&mut self, result: Result<(), AppError>, effects: &mut Vec<Effect>) {
        if self.view.phase != DjPhase::Speaking {
            return;
        }
        if result.is_err() {
            self.stop_voice_polling(effects);
            self.view_mut().phase = DjPhase::Playing;
        }
    }

    pub(crate) fn voice_playing(&mut self, playing: bool, effects: &mut Vec<Effect>) {
        if self.view.phase != DjPhase::Speaking {
            return;
        }
        if !playing {
            self.stop_voice_polling(effects);
            self.view_mut().phase = DjPhase::Playing;
        }
    }

    pub(crate) fn done(&mut self, done: Done, _now: Instant, effects: &mut Vec<Effect>) {
        match done {
            Done::Spoken { ticket, result } => {
                if ticket != self.ticket || !self.view.is_active() || self.view.muted {
                    return;
                }
                match result {
                    Ok(bytes) => {
                        self.view_mut().phase = DjPhase::Speaking;
                        effects.push(Effect::Audio(AudioOp::PlayVoice(bytes)));
                        self.start_voice_polling(effects);
                    }
                    Err(_) => {
                        // Graceful fallback: keep the caption visible and continue playing music.
                        self.view_mut().phase = DjPhase::Playing;
                    }
                }
            }
        }
    }

    /// Observes playback transitions: tracks played count in the current set, and auto-triggers a new
    /// DJ set + vibe transition + spoken intro after 4 tracks.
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

        // Queue finished cleanly: advance to next DJ set automatically.
        if playback.state == PlaybackState::Stopped && self.view.tracks_played_in_set > 0 {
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
                }
            }
        }
    }

    fn advance_auto_set(&mut self, ctx: &DjContext<'_>, now: Instant, effects: &mut Vec<Effect>) {
        let next_vibe = self.view.effective_vibe.next();
        let next_vibe = if next_vibe == DjVibe::Auto { DjVibe::Energia } else { next_vibe };
        self.view_mut().effective_vibe = next_vibe;
        self.start_set(ctx, now, effects);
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
        let mut tracks: Vec<Track> = (1..=10).map(track).collect();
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

    #[test]
    fn italian_script_generator_mentions_name_artist_plays_and_upcoming_tracks() {
        let library = sample_library();
        let pool = library.feed_source.as_deref().unwrap();
        let script = generate_dj_script(&DjScriptContext {
            display_name: Some("Marco"),
            hour: 22,
            vibe: DjVibe::Notturno,
            set_number: 1,
            top_artist: Some(("Artista 1", 12)),
            tracks: &pool[..3],
        });
        assert!(script.contains("Notte fonda Marco"));
        assert!(script.contains("Artista 1"));
        assert!(script.contains("12 ascolti"));
        assert!(script.contains(&pool[0].title));
        assert!(script.contains(&pool[1].title));
        assert!(script.contains(&pool[2].title));
        assert!(script.chars().count() <= MAX_DJ_SCRIPT_CHARS);
    }

    #[test]
    fn dj_starts_speaks_polls_and_auto_transitions_every_4_tracks() {
        let library = sample_library();
        let downloads = DownloadsView::default();
        let mut dj = Dj::new(None, 7, 1_700_000_000);
        let now = Instant::now();
        let mut effects = Vec::new();

        let ctx = DjContext {
            library: &library,
            downloads: &downloads,
            display_name: Some("Marco"),
            session: None,
        };
        dj.apply(DjCmd::Start, ctx, now, &mut effects);
        assert_eq!(dj.view.phase, DjPhase::Preparing);
        assert_eq!(dj.view.set_number, 1);
        assert_eq!(dj.view.set_tracks.len(), SET_QUEUE_SIZE);
        assert!(dj.view.caption.is_some());
        assert_eq!(dj.take_playback().len(), 1);
        assert!(effects.iter().any(|e| matches!(e, Effect::Run(effect::Job::Dj(Job::Speak { .. })))));

        // TTS arrives -> Speaking + PlayVoice + VoicePoll
        let ticket = dj.ticket;
        effects.clear();
        dj.done(Done::Spoken { ticket, result: Ok(vec![1, 2, 3]) }, now, &mut effects);
        assert_eq!(dj.view.phase, DjPhase::Speaking);
        assert!(effects.iter().any(|e| matches!(e, Effect::Audio(AudioOp::PlayVoice(_)))));
        assert!(dj.voice_polling);

        // Voice finishes -> Playing
        effects.clear();
        dj.voice_playing(false, &mut effects);
        assert_eq!(dj.view.phase, DjPhase::Playing);
        assert!(!dj.voice_polling);

        // Simulate playing 4 tracks and reaching track 5 -> auto-triggers set #2!
        let mut queue = Queue::default();
        queue.replace(dj.view.set_tracks.to_vec(), 0, 1);
        let mut pb = PlaybackView {
            state: PlaybackState::Playing,
            queue: Arc::new(queue),
            started: 1,
            ..PlaybackView::default()
        };
        let ctx = DjContext {
            library: &library,
            downloads: &downloads,
            display_name: Some("Marco"),
            session: None,
        };
        dj.observe_playback(&pb, &ctx, now, &mut effects);
        assert_eq!(dj.view.tracks_played_in_set, 1);

        for step in 2..=5 {
            Arc::make_mut(&mut pb.queue).jump(step - 1);
            pb.started = step as u64;
            effects.clear();
            dj.observe_playback(&pb, &ctx, now, &mut effects);
        }
        assert_eq!(dj.view.set_number, 2, "after 4 tracks, DJ auto-transitions to set 2");
        assert_eq!(dj.take_playback().len(), 1);
    }
}
