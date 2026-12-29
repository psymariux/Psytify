//! The listener's Spotify account: signing in with the browser's `sp_dc` cookie, `spotify.json`
//! and the list of what they have there. The tracks of a set are read, matched and imported by the
//! external sources (`state::external`), which receive the connected account from this domain in
//! the passing after each input.
//!
//! Connecting validates the cookie, exchanges it for a web-player token and asks Spotify who the
//! account is in a single cancellable job. Each attempt has a number, and the answers of an
//! abandoned one are discarded. At startup a saved account is already `On` and its library is read
//! in the background, without a word if Spotify is out of reach.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::Notify;

use crate::auth::Secret;
use crate::catalog::Load;
use crate::effect::{self, Effect};
use crate::error::AppError;
use crate::spotify::auth::StoredNuance;
use crate::spotify::{Client, Endpoints, FileLock, SpotifyAccount, SpotifyLibrary};

/// Events kept in the view, as the external sources do.
const EVENTS: usize = 32;

/// The domain's commands.
#[derive(Debug, Clone)]
pub enum SpotifyCmd {
    /// One-click desktop sign-in: opens Spotify's login page in an isolated browser window and
    /// captures `sp_dc` automatically as soon as the listener finishes signing in.
    Login,
    /// Connects using a pasted `sp_dc` cookie of a browser session on `open.spotify.com`.
    Connect { cookie: Secret },
    /// Gives up waiting for the connection attempt in flight.
    Cancel,
    /// Forgets the account and its cookie on this computer; playlists already saved stay.
    Disconnect,
    /// Reads the library again.
    Refresh,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SpotifyStatus {
    #[default]
    Off,
    /// Exchanging the cookie for a token and reading the account.
    Waiting,
    On,
}

/// Something the frontend must make known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpotifyEvent {
    Connected {
        name: String,
    },
    /// The pasted text is not a valid `sp_dc` cookie: Spotify was not called.
    InvalidCookie,
    /// The connection, or reading the library again, did not succeed.
    Failed(AppError),
    /// Spotify no longer accepts the saved cookie: the account is off.
    SignedOut,
}

impl SpotifyEvent {
    pub fn message(&self) -> Option<String> {
        Some(match self {
            Self::Connected { name } => format!("Spotify collegato: {name}."),
            Self::InvalidCookie => crate::spotify::invalid_cookie().to_string(),
            Self::Failed(err) => err.to_string(),
            Self::SignedOut => crate::spotify::signed_out().to_string(),
        })
    }

    pub fn is_error(&self) -> bool {
        !matches!(self, Self::Connected { .. })
    }
}

/// A [`SpotifyEvent`] with its sequence number, which grows with each event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyRaised {
    pub seq: u64,
    pub event: SpotifyEvent,
}

/// What the frontends see of the domain.
#[derive(Debug, Clone, Default)]
pub struct SpotifyView {
    pub status: SpotifyStatus,
    pub account: Option<SpotifyAccount>,
    /// `Idle` with status `On`: not read yet (Spotify was out of reach at startup), `Refresh` asks.
    pub library: Load<Arc<SpotifyLibrary>>,
    /// The latest events, from the oldest: a frontend shows those with a new `seq`, in order.
    pub events: Arc<VecDeque<SpotifyRaised>>,
}

/// The domain's async jobs.
#[derive(Debug)]
pub(crate) enum Job {
    /// Opens the Spotify login window, pre-warms the TOTP nuance while the listener signs in, and
    /// exchanges the captured `sp_dc` cookie right away.
    Login {
        endpoints: Endpoints,
        lang: String,
        cached_nuance: Option<StoredNuance>,
        cancel: Arc<Notify>,
        file: Option<PathBuf>,
        lock: FileLock,
        attempt: u64,
    },
    /// Exchanges a pasted cookie for a web-player token and reads `/me`.
    Connect {
        endpoints: Endpoints,
        cookie: Secret,
        cached_nuance: Option<StoredNuance>,
        cancel: Arc<Notify>,
        file: Option<PathBuf>,
        lock: FileLock,
        attempt: u64,
    },
    Library {
        client: Client,
        ticket: u64,
    },
    /// Writes `spotify.json` for an account the domain has accepted.
    Persist {
        client: Client,
    },
    Forget {
        file: Option<PathBuf>,
        lock: FileLock,
    },
}

/// The outcome of a [`Job`].
#[derive(Debug)]
pub(crate) enum Done {
    Connected {
        attempt: u64,
        result: Result<Client, AppError>,
    },
    Library {
        ticket: u64,
        result: Result<Box<SpotifyLibrary>, AppError>,
    },
    /// `spotify.json` written or removed.
    Filed,
}

impl Job {
    pub(crate) async fn run(self) -> Done {
        match self {
            Self::Login { endpoints, lang, cached_nuance, cancel, file, lock, attempt } => {
                // Pre-warm the TOTP nuance in the background while the listener signs in inside the
                // browser window so exchanging `sp_dc` finishes in ~250 ms right afterward.
                let warmer = if cached_nuance.is_none() {
                    let ep = endpoints.clone();
                    Some(tokio::spawn(async move { Client::warm_nuance(&ep).await }))
                } else {
                    None
                };
                let cookie = crate::spotify::login::sign_in(&lang, Arc::clone(&cancel)).await;
                let nuance = match (cached_nuance, warmer) {
                    (Some(n), _) => Some(n),
                    (None, Some(handle)) => {
                        if cookie.is_ok() {
                            handle.await.ok().flatten()
                        } else {
                            handle.abort();
                            None
                        }
                    }
                    (None, None) => None,
                };
                let result = match cookie {
                    Ok(sp_dc) => {
                        let connect = Client::connect_with_nuance(endpoints, sp_dc, nuance, file, lock);
                        tokio::select! {
                            () = cancel.notified() => Err(AppError::AuthCancelled),
                            result = connect => result,
                        }
                    }
                    Err(err) => Err(err),
                };
                Done::Connected { attempt, result }
            }
            Self::Connect { endpoints, cookie, cached_nuance, cancel, file, lock, attempt } => {
                let connect = Client::connect_with_nuance(
                    endpoints,
                    cookie.expose().to_owned(),
                    cached_nuance,
                    file,
                    lock,
                );
                let result = tokio::select! {
                    () = cancel.notified() => Err(AppError::AuthCancelled),
                    result = connect => result,
                };
                Done::Connected { attempt, result }
            }
            Self::Library { client, ticket } => {
                Done::Library { ticket, result: client.library().await.map(Box::new) }
            }
            Self::Persist { client } => {
                client.persist().await;
                Done::Filed
            }
            Self::Forget { file, lock } => {
                crate::spotify::api::forget(file, lock).await;
                Done::Filed
            }
        }
    }

    pub(crate) fn lost(&self) -> Done {
        let lost = || AppError::Network;
        match self {
            Self::Login { attempt, .. } | Self::Connect { attempt, .. } => {
                Done::Connected { attempt: *attempt, result: Err(lost()) }
            }
            Self::Library { ticket, .. } => Done::Library { ticket: *ticket, result: Err(lost()) },
            Self::Persist { .. } | Self::Forget { .. } => Done::Filed,
        }
    }
}

/// The domain's state.
#[derive(Debug, Default)]
pub(crate) struct Spotify {
    pub(crate) view: Arc<SpotifyView>,
    pub(crate) endpoints: Endpoints,
    file: Option<PathBuf>,
    lock: FileLock,
    /// The connected account, if signed in.
    client: Option<Client>,
    /// Anonymous web-player client for public catalog reads (search, albums, public playlists),
    /// kept alongside the endpoints it was created for.
    anonymous: Option<(Endpoints, Client)>,
    /// The number of the last connection attempt.
    attempt: u64,
    /// Stops the connection attempt in flight.
    wait: Option<Arc<Notify>>,
    /// The library read in flight: its number, and whether a failure goes unsaid.
    reading: Option<(u64, bool)>,
    reads: u64,
    events: u64,
}

impl Spotify {
    /// Where `spotify.json` sits; an account saved there is connected from the start.
    pub(crate) fn with_file(mut self, file: Option<PathBuf>) -> Self {
        self.client = file
            .as_deref()
            .and_then(|path| Client::restore(self.endpoints.clone(), path, Arc::clone(&self.lock)));
        self.file = file;
        if let Some(client) = &self.client {
            let account = client.account().clone();
            let view = self.view_mut();
            view.status = SpotifyStatus::On;
            view.account = Some(account);
        }
        self
    }

    /// The connected account, for whoever reads its sets.
    pub(crate) fn client(&self) -> Option<Client> {
        self.client.clone()
    }

    /// Client for public Spotify reads (search, public albums and playlists): the signed-in
    /// account when connected, otherwise a shared anonymous web-player client.
    pub(crate) fn public_client(&mut self) -> Option<Client> {
        if let Some(client) = &self.client {
            return Some(client.clone());
        }
        let reuse = self.anonymous.as_ref().is_some_and(|(ep, _)| ep == &self.endpoints);
        if !reuse {
            self.anonymous =
                Client::anonymous(self.endpoints.clone()).ok().map(|c| (self.endpoints.clone(), c));
        }
        self.anonymous.as_ref().map(|(_, client)| client.clone())
    }

    pub(crate) fn start(&mut self, effects: &mut Vec<Effect>) {
        self.read(true, effects);
    }

    /// The core closes: any connection attempt in flight is cancelled.
    pub(crate) fn close(&mut self) {
        self.stop_waiting();
    }

    /// The passing after each input: a refused cookie, found by any job, turns the account off.
    pub(crate) fn settle(&mut self) {
        if !self.client.as_ref().is_some_and(Client::expired) {
            return;
        }
        self.client = None;
        self.reading = None;
        let waiting = self.wait.is_some() || self.view.status == SpotifyStatus::Waiting;
        let view = self.view_mut();
        view.status = if waiting { SpotifyStatus::Waiting } else { SpotifyStatus::Off };
        view.account = None;
        view.library = Load::Idle;
        self.raise(SpotifyEvent::SignedOut);
    }

    pub(crate) fn apply(&mut self, command: SpotifyCmd, effects: &mut Vec<Effect>) {
        match command {
            SpotifyCmd::Login => {
                self.stop_waiting();
                self.attempt += 1;
                let cancel = Arc::new(Notify::new());
                self.wait = Some(Arc::clone(&cancel));
                self.view_mut().status = SpotifyStatus::Waiting;
                let cached_nuance = self.warm_cached_nuance();
                let lang = match crate::locale::get() {
                    crate::locale::Locale::It => "it",
                    crate::locale::Locale::En => "en",
                }
                .to_owned();
                let job = Job::Login {
                    endpoints: self.endpoints.clone(),
                    lang,
                    cached_nuance,
                    cancel,
                    file: self.file.clone(),
                    lock: Arc::clone(&self.lock),
                    attempt: self.attempt,
                };
                Self::run(effects, job);
            }
            SpotifyCmd::Connect { cookie } => {
                let Some(clean) = crate::spotify::clean_cookie(cookie.expose()) else {
                    self.raise(SpotifyEvent::InvalidCookie);
                    return;
                };
                self.stop_waiting();
                self.attempt += 1;
                let cancel = Arc::new(Notify::new());
                self.wait = Some(Arc::clone(&cancel));
                self.view_mut().status = SpotifyStatus::Waiting;
                let cached_nuance = self.warm_cached_nuance();
                let job = Job::Connect {
                    endpoints: self.endpoints.clone(),
                    cookie: Secret::new(clean),
                    cached_nuance,
                    cancel,
                    file: self.file.clone(),
                    lock: Arc::clone(&self.lock),
                    attempt: self.attempt,
                };
                Self::run(effects, job);
            }
            SpotifyCmd::Cancel => {
                if self.view.status == SpotifyStatus::Waiting {
                    self.stop_waiting();
                    self.attempt += 1;
                    self.back();
                }
            }
            SpotifyCmd::Disconnect => {
                if self.view.status == SpotifyStatus::Off {
                    return;
                }
                self.stop_waiting();
                self.attempt += 1;
                self.reading = None;
                if let Some(client) = self.client.take() {
                    client.close();
                }
                let view = self.view_mut();
                view.status = SpotifyStatus::Off;
                view.account = None;
                view.library = Load::Idle;
                Self::run(effects, Job::Forget { file: self.file.clone(), lock: Arc::clone(&self.lock) });
            }
            SpotifyCmd::Refresh => {
                if let Some((_, quiet)) = &mut self.reading {
                    // Already on its way: now a failure is said.
                    *quiet = false;
                } else if let Some(client) = &self.client {
                    client.forget_memory();
                    self.read(false, effects);
                }
            }
        }
    }

    pub(crate) fn done(&mut self, done: Done, effects: &mut Vec<Effect>) {
        match done {
            Done::Connected { attempt, result } => {
                if attempt != self.attempt {
                    return;
                }
                self.wait = None;
                match result {
                    Ok(client) => self.connected(client, effects),
                    Err(AppError::AuthCancelled) => self.back(),
                    Err(err) => self.failed(err),
                }
            }
            Done::Library { ticket, result } => self.library_arrived(ticket, result),
            Done::Filed => {}
        }
    }

    fn warm_cached_nuance(&self) -> Option<StoredNuance> {
        self.client
            .as_ref()
            .and_then(Client::cached_nuance)
            .or_else(|| self.anonymous.as_ref().and_then(|(_, client)| client.cached_nuance()))
    }

    fn connected(&mut self, client: Client, effects: &mut Vec<Effect>) {
        if let Some(old) = self.client.replace(client.clone()) {
            old.close();
        }
        self.reading = None;
        let account = client.account().clone();
        let name = account.name.clone();
        let view = self.view_mut();
        view.status = SpotifyStatus::On;
        view.account = Some(account);
        view.library = Load::Idle;
        self.raise(SpotifyEvent::Connected { name });
        Self::run(effects, Job::Persist { client });
        self.read(false, effects);
    }

    /// An attempt did not succeed: what was there before stays.
    fn failed(&mut self, err: AppError) {
        self.back();
        self.raise(SpotifyEvent::Failed(err));
    }

    /// The status out of `Waiting`.
    fn back(&mut self) {
        let status = if self.client.is_some() { SpotifyStatus::On } else { SpotifyStatus::Off };
        self.view_mut().status = status;
    }

    fn stop_waiting(&mut self) {
        if let Some(wait) = self.wait.take() {
            wait.notify_one();
        }
    }

    /// Asks for the library. What is already shown stays until the new one arrives.
    fn read(&mut self, quiet: bool, effects: &mut Vec<Effect>) {
        let Some(client) = self.client.clone() else { return };
        self.reads += 1;
        self.reading = Some((self.reads, quiet));
        if self.view.library.needs_load() {
            self.view_mut().library = Load::Loading;
        }
        Self::run(effects, Job::Library { client, ticket: self.reads });
    }

    fn library_arrived(&mut self, ticket: u64, result: Result<Box<SpotifyLibrary>, AppError>) {
        let Some((_, quiet)) = self.reading.filter(|(current, _)| *current == ticket) else { return };
        self.reading = None;
        // A refused cookie is said by `settle`, which follows.
        let unsaid = quiet || self.client.as_ref().is_some_and(Client::expired);
        match result {
            Ok(library) => self.view_mut().library = Load::Ready(Arc::from(library)),
            Err(err) if self.view.library.ready().is_some() => {
                if !unsaid {
                    self.raise(SpotifyEvent::Failed(err));
                }
            }
            Err(err) => {
                self.view_mut().library = if unsaid { Load::Idle } else { Load::Failed(err) };
            }
        }
    }

    fn view_mut(&mut self) -> &mut SpotifyView {
        Arc::make_mut(&mut self.view)
    }

    fn run(effects: &mut Vec<Effect>, job: Job) {
        effects.push(Effect::Run(effect::Job::Spotify(job)));
    }

    fn raise(&mut self, event: SpotifyEvent) {
        self.events += 1;
        let raised = SpotifyRaised { seq: self.events, event };
        let events = Arc::make_mut(&mut self.view_mut().events);
        events.push_back(raised);
        while events.len() > EVENTS {
            events.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Command;
    use crate::spotify::auth::now_ms;
    use crate::spotify::fake::{self, ok, reply};
    use crate::state::{CoreState, Input};

    const COOKIE: &str = "AQtest-cookie-1234567890";
    const TEST_BUNDLE_JS: &str = r#"x=1;ej=[{secret:'Ab9_x"z',version:7}].map(e=>e)"#;

    fn command(state: &mut CoreState, command: SpotifyCmd) -> Vec<Effect> {
        state.apply(Input::Command(Command::Spotify(command)), std::time::Instant::now())
    }

    fn done(state: &mut CoreState, done: Done) -> Vec<Effect> {
        state.apply(Input::Done(effect::Done::Spotify(done)), std::time::Instant::now())
    }

    fn job(effects: Vec<Effect>) -> Job {
        effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Run(effect::Job::Spotify(job)) => Some(job),
                _ => None,
            })
            .expect("a Spotify job")
    }

    fn runs_or_opens(effects: &[Effect]) -> bool {
        effects.iter().any(|effect| matches!(effect, Effect::Run(_) | Effect::OpenUrl(_)))
    }

    fn connect() -> SpotifyCmd {
        SpotifyCmd::Connect { cookie: Secret::new(format!("  sp_dc={COOKIE}; ")) }
    }

    fn events(state: &CoreState) -> Vec<SpotifyEvent> {
        state.spotify.view.events.iter().map(|raised| raised.event.clone()).collect()
    }

    fn token_reply(access: &str) -> String {
        let exp = now_ms() + 3_600_000;
        ok(&format!(
            r#"{{"clientId":"c","accessToken":"{access}","accessTokenExpirationTimestampMs":{exp},"isAnonymous":false}}"#
        ))
    }

    /// The whole way against a fake Spotify: cookie, web-player token, account, file, library.
    #[tokio::test]
    async fn connecting_exchanges_the_cookie_and_saves_the_account() {
        let spotify = fake::start_handler(|req| match fake::path(req) {
            "/" => ok(r#"<script src="/web-player/web-player.abc123.js"></script>"#),
            "/web-player/web-player.abc123.js" => ok(TEST_BUNDLE_JS),
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => token_reply("at"),
            "/gql" => {
                let body = fake::body(req);
                if body.contains("profileAttributes") {
                    ok(r#"{"data":{"me":{"profile":{"uri":"spotify:user:me","username":"me","name":"Io"}}}}"#)
                } else if body.contains("fetchLibraryTracks") {
                    ok(r#"{"data":{"me":{"library":{"tracks":{"totalCount":7,"pagingInfo":{"offset":0,"limit":1},"items":[]}}}}}"#)
                } else {
                    ok(r#"{"data":{"me":{"libraryV3":{"totalCount":0,"pagingInfo":{"offset":0,"limit":50},"items":[]}}}}"#)
                }
            }
            _ => reply(404, "", "{}"),
        })
        .await;
        let dir = std::env::temp_dir().join(format!("psytify-spotify-flow-{}", uuid::Uuid::new_v4()));
        let file = dir.join("spotify.json");
        let mut state = CoreState::default();
        state.spotify.endpoints = spotify.endpoints.clone();
        state = state.with_spotify(Some(file.clone()));

        let connecting = job(command(&mut state, connect()));
        assert_eq!(state.spotify.view.status, SpotifyStatus::Waiting);
        let outcome = connecting.run().await;

        let effects = done(&mut state, outcome);
        assert_eq!(state.spotify.view.status, SpotifyStatus::On);
        assert_eq!(state.spotify.view.account.as_ref().map(|a| a.name.as_str()), Some("Io"));
        assert_eq!(events(&state), [SpotifyEvent::Connected { name: "Io".into() }]);
        for effect in effects {
            if let Effect::Run(effect::Job::Spotify(job)) = effect {
                let outcome = job.run().await;
                done(&mut state, outcome);
            }
        }
        assert_eq!(state.spotify.view.library.ready().map(|library| library.liked), Some(7));
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains(COOKIE));
        assert!(!saved.contains("\"at\""), "the access token stays in memory");

        // Restarted: on at once, without a request.
        let restarted = CoreState::default().with_spotify(Some(file.clone()));
        assert_eq!(restarted.spotify.view.status, SpotifyStatus::On);
        assert_eq!(restarted.spotify.view.account.as_ref().map(|a| a.id.as_str()), Some("me"));

        let forget = job(command(&mut state, SpotifyCmd::Disconnect));
        assert_eq!(state.spotify.view.status, SpotifyStatus::Off);
        assert!(state.spotify.view.account.is_none() && state.spotify.client().is_none());
        forget.run().await;
        assert!(!file.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_text_that_is_not_a_cookie_does_not_call_spotify() {
        let mut state = CoreState::default();
        let effects = command(&mut state, SpotifyCmd::Connect { cookie: Secret::new("too short") });
        assert!(!runs_or_opens(&effects), "{effects:?}");
        assert_eq!(state.spotify.view.status, SpotifyStatus::Off);
        assert_eq!(events(&state), [SpotifyEvent::InvalidCookie]);
    }

    #[tokio::test]
    async fn cancelling_stops_the_wait_and_its_late_answer_is_ignored() {
        let mut state = CoreState::default();
        let wait = job(command(&mut state, connect()));
        assert_eq!(state.spotify.view.status, SpotifyStatus::Waiting);
        command(&mut state, SpotifyCmd::Cancel);
        assert_eq!(state.spotify.view.status, SpotifyStatus::Off);
        let outcome = wait.run().await;
        assert!(matches!(&outcome, Done::Connected { result: Err(AppError::AuthCancelled), .. }));
        done(&mut state, outcome);
        assert!(events(&state).is_empty());
    }

    fn saved_state(endpoints: Endpoints) -> (CoreState, PathBuf) {
        let dir = std::env::temp_dir().join(format!("psytify-spotify-state-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = now_ms();
        let json = format!(
            r#"{{"sp_dc":"{COOKIE}","account_id":"me","name":"Io","nuance":{{"v":7,"s":"G4ZDCMBUGUYDQMZRGE3TINBRGE3Q","fetched_at":{now}}}}}"#
        );
        std::fs::write(dir.join("spotify.json"), json).unwrap();
        let mut state = CoreState::default();
        state.spotify.endpoints = endpoints;
        (state.with_spotify(Some(dir.join("spotify.json"))), dir)
    }

    #[test]
    fn offline_at_startup_is_not_told_but_a_refresh_is() {
        let (mut state, dir) = saved_state(Endpoints::default());
        let effects = state.apply(Input::Start, std::time::Instant::now());
        assert!(matches!(job(effects), Job::Library { ticket: 1, .. }));
        assert!(state.spotify.view.library.is_loading());
        done(&mut state, Done::Library { ticket: 1, result: Err(crate::spotify::offline()) });
        assert_eq!(state.spotify.view.library, Load::Idle);
        assert!(events(&state).is_empty());

        command(&mut state, SpotifyCmd::Refresh);
        assert!(command(&mut state, SpotifyCmd::Refresh).is_empty(), "one read at a time");
        done(&mut state, Done::Library { ticket: 1, result: Ok(Box::default()) });
        assert!(state.spotify.view.library.is_loading(), "a superseded answer");
        done(&mut state, Done::Library { ticket: 2, result: Err(crate::spotify::offline()) });
        assert_eq!(state.spotify.view.library, Load::Failed(crate::spotify::offline()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_refused_cookie_turns_the_account_off_with_a_notice() {
        let spotify = fake::start_handler(|req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => reply(401, "", "{}"),
            _ => reply(404, "", "{}"),
        })
        .await;
        let (mut state, dir) = saved_state(spotify.endpoints.clone());
        let read = job(state.apply(Input::Start, std::time::Instant::now()));
        let outcome = read.run().await;
        done(&mut state, outcome);
        assert_eq!(state.spotify.view.status, SpotifyStatus::Off);
        assert!(state.spotify.view.account.is_none());
        assert_eq!(state.spotify.view.library, Load::Idle);
        assert_eq!(events(&state), [SpotifyEvent::SignedOut]);
        assert!(!dir.join("spotify.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    // ---------- With the external sources ----------

    use crate::api::{SourceItem, SourceKind, SourcePlaylistPage};
    use crate::command::ExternalCmd;
    use crate::config::Config;
    use crate::spotify::{LIKED, liked_sheet};
    use crate::state::external;
    use crate::testing::fake_backend;

    fn external_command(state: &mut CoreState, command: ExternalCmd) -> Vec<Effect> {
        state.apply(Input::Command(Command::External(command)), std::time::Instant::now())
    }

    fn external_job(effects: Vec<Effect>) -> external::Job {
        effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Run(effect::Job::External(job)) => Some(job),
                _ => None,
            })
            .expect("an external job")
    }

    fn external_done(state: &mut CoreState, done: external::Done) -> Vec<Effect> {
        state.apply(Input::Done(effect::Done::External(done)), std::time::Instant::now())
    }

    fn song(id: &str, title: &str) -> SourceItem {
        SourceItem {
            source: SourceKind::Spotify,
            id: id.into(),
            title: title.into(),
            artist: "Mina".into(),
            duration_ms: Some(180_000),
            cover_url: None,
        }
    }

    /// A core with a saved account, on the backend `server`, with the liked songs open and read.
    fn liked_open(server: Option<String>, items: Vec<SourceItem>) -> (CoreState, PathBuf) {
        let mut config = Config::default();
        config.core.server = server;
        let (_, dir) = saved_state(Endpoints::default());
        let mut state = CoreState::new(config, None, 1).with_spotify(Some(dir.join("spotify.json")));
        let effects = external_command(&mut state, ExternalCmd::OpenPlaylist(liked_sheet()));
        let external::Job::SpotifySet { ticket, ref id, fresh: false, .. } = external_job(effects) else {
            panic!("the set is read from Spotify")
        };
        assert_eq!(id, LIKED);
        let page = SourcePlaylistPage {
            source: SourceKind::Spotify,
            id: LIKED.into(),
            title: String::new(),
            owner: String::new(),
            items,
        };
        let source = SourceKind::Spotify;
        external_done(&mut state, external::Done::Playlist { ticket, source, result: Ok(Box::new(page)) });
        (state, dir)
    }

    #[test]
    fn without_an_account_a_set_says_to_connect() {
        let mut state = CoreState::default();
        let effects = external_command(&mut state, ExternalCmd::OpenPlaylist(liked_sheet()));
        assert!(!runs_or_opens(&effects), "{effects:?}");
        let open = state.external.view.open.as_ref().unwrap();
        assert_eq!(open.items, Load::Failed(crate::spotify::not_connected()));
    }

    #[test]
    fn retry_reads_again_and_a_new_account_drops_the_old_tracks() {
        let (mut state, dir) = liked_open(None, vec![song("a", "Se telefonando")]);
        let open = |state: &CoreState| state.external.view.open.as_ref().unwrap().items.clone();
        assert_eq!(open(&state).ready().map(|items| items.len()), Some(1));
        command(&mut state, SpotifyCmd::Disconnect);
        assert!(open(&state).ready().is_some(), "what was read stays on screen");
        let other = saved_state(Endpoints::default()).1;
        state = state.with_spotify(Some(other.join("spotify.json")));
        assert_eq!(open(&state), Load::Idle);
        let effects = external_command(&mut state, ExternalCmd::RetryPlaylist);
        assert!(matches!(external_job(effects), external::Job::SpotifySet { fresh: true, .. }));
        std::fs::remove_dir_all(dir).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }

    /// A press on a Spotify track: the catalogue is searched once, and its track is imported.
    #[tokio::test]
    async fn a_pressed_track_is_matched_to_the_catalogue_then_imported_from_it() {
        let search = r#"{"tracks":[{"id":5,"title":"Se telefonando","artist":{"id":1,"name":"Mina"},
            "duration_ms":181000}],"artists":[],"albums":[],"playlists":[]}"#;
        let backend = fake_backend::start_routes(vec![
            ("GET /v1/meta/search", search.to_owned()),
            ("POST /v1/meta/tracks/5/resolve", r#"{"album":null,"tracks":[]}"#.to_owned()),
        ])
        .await;
        let items = vec![song("a", "Se telefonando"), song("b", "Un altro brano")];
        let (mut state, dir) = liked_open(Some(backend.url.clone()), items);
        let play =
            |id: &str| ExternalCmd::PlaySource { source: SourceKind::Spotify, id: id.into(), video: false };

        for _ in 0..2 {
            let job = external_job(external_command(&mut state, play("a")));
            assert!(matches!(job, external::Job::Match { .. }));
            let done = job.run().await;
            external_done(&mut state, done);
        }
        assert_eq!(backend.count("/v1/meta/search"), 1, "searched once");
        let resolved = backend.hits().iter().filter(|hit| *hit == "POST /v1/meta/tracks/5/resolve").count();
        assert_eq!(resolved, 2);

        let done = external_job(external_command(&mut state, play("b"))).run().await;
        let external::Done::Imported { result, .. } = &done else { panic!("an import: {done:?}") };
        assert!(matches!(result, Err(AppError::Api { status: 404, .. })), "{result:?}");
        assert!(!backend.hits().iter().any(|hit| hit.contains("spotify")), "the server never sees it");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saving_and_playing_a_set_match_each_track_in_turn() {
        let items = vec![song("a", "Uno"), song("b", "Due")];
        let (mut state, dir) = liked_open(None, items);
        let save = ExternalCmd::SavePlaylist { id: uuid::Uuid::from_u128(1) };
        let job = external_job(external_command(&mut state, save));
        assert!(matches!(&job, external::Job::Match { item, .. } if item.id == "a"), "{job:?}");
        assert_eq!(state.library.view.playlists[0].pending.len(), 2);

        // Disconnected: the saved playlist goes on importing.
        command(&mut state, SpotifyCmd::Disconnect);
        let external::Job::Match { target, .. } = job else { unreachable!() };
        let failed = Err(AppError::InvalidResponse);
        let effects = external_done(&mut state, external::Done::Imported { target, result: failed });
        assert!(matches!(external_job(effects), external::Job::Match { item, .. } if item.id == "b"));

        let effects = external_command(&mut state, ExternalCmd::PlayPlaylist { start: 0, video: false });
        assert!(matches!(external_job(effects), external::Job::Match { item, .. } if item.id == "a"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn default_search_uses_anonymous_spotify_and_plays_matched_song() {
        use crate::command::{CatalogCmd, SettingsCmd};
        use crate::config::CatalogSource;

        let spotify = fake::start_handler(|req| match fake::path(req) {
            "/" => ok(r#"<script src="/web-player/web-player.abc123.js"></script>"#),
            "/web-player/web-player.abc123.js" => ok(TEST_BUNDLE_JS),
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => {
                assert!(fake::target(req).contains("reason=init"), "anonymous token uses reason=init");
                assert!(!req.to_ascii_lowercase().contains("cookie:"), "anonymous token sends no cookie");
                let exp = now_ms() + 3_600_000;
                ok(&format!(
                    r#"{{"clientId":"c","accessToken":"anon-tok","accessTokenExpirationTimestampMs":{exp},"isAnonymous":true}}"#
                ))
            }
            "/gql" => {
                let body = fake::body(req);
                if body.contains("searchDesktop") {
                    ok(r#"{"data":{"searchV2":{
                        "tracksV2":{"items":[{"item":{"__typename":"TrackResponseWrapper","data":{
                            "__typename":"Track","uri":"spotify:track:sp1","name":"Se telefonando",
                            "duration":{"totalMilliseconds":180000},
                            "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]},
                            "albumOfTrack":{"uri":"spotify:album:al1","name":"Studio Uno","coverArt":{"sources":[{"url":"https://i.scdn.co/c","width":300}]}}
                        }}}]},
                        "albumsV2":{"items":[{"__typename":"AlbumResponseWrapper","data":{
                            "__typename":"Album","uri":"spotify:album:al1","name":"Studio Uno","type":"ALBUM",
                            "date":{"year":1966},
                            "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]},
                            "coverArt":{"sources":[{"url":"https://i.scdn.co/c","width":300}]}
                        }}]},
                        "playlists":{"items":[]}
                    }}}"#)
                } else if body.contains("getAlbum") {
                    ok(r#"{"data":{"albumUnion":{"__typename":"Album",
                        "coverArt":{"sources":[{"url":"https://i.scdn.co/c","width":300}]},
                        "tracksV2":{"totalCount":1,"items":[{"track":{
                            "uri":"spotify:track:sp1","name":"Se telefonando",
                            "duration":{"totalMilliseconds":180000},
                            "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]}
                        }}]}}}}"#)
                } else {
                    reply(400, "", "{}")
                }
            }
            _ => reply(404, "", "{}"),
        })
        .await;

        let track_id = uuid::Uuid::from_u128(42);
        let artist_id = uuid::Uuid::from_u128(43);
        let album_id = uuid::Uuid::from_u128(44);
        let resolved_json = format!(
            r#"{{"album":null,"tracks":[{{
                "id":"{track_id}","title":"Se telefonando","track_no":1,
                "duration_ms":180000,"audio_format":"flac","downloadable":true,
                "has_video":false,"video_ready":false,"cover_url":null,
                "artist":{{"id":"{artist_id}","name":"Mina"}},
                "album":{{"id":"{album_id}","title":"Studio Uno"}},
                "licence":{{"kind":"external","attribution":""}},
                "created_at":"2026-01-01T00:00:00Z"
            }}]}}"#
        );
        let backend_search = r#"{"tracks":[{"id":5,"title":"Se telefonando","artist":{"id":1,"name":"Mina"},
            "duration_ms":180000}],"artists":[],"albums":[],"playlists":[]}"#;
        let backend = fake_backend::start_routes(vec![
            ("GET /v1/meta/search", backend_search.to_owned()),
            ("POST /v1/meta/tracks/5/resolve", resolved_json),
        ])
        .await;

        let mut config = Config::default();
        assert_eq!(config.core.catalog_source, CatalogSource::Spotify);
        config.core.server = Some(backend.url.clone());
        let mut state = CoreState::new(config, None, 1);
        state.spotify.endpoints = spotify.endpoints.clone();

        // Search without signing in to Spotify: default source hits Spotify GraphQL anonymously.
        let effects = state.apply(
            Input::Command(Command::Catalog(CatalogCmd::Search("Se telefonando".into()))),
            std::time::Instant::now(),
        );
        let meta_job = effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Run(effect::Job::Catalog(job @ crate::state::catalog::Job::Meta { .. })) => Some(job),
                _ => None,
            })
            .expect("meta search job");
        let meta_done = meta_job.run().await;
        state.apply(Input::Done(effect::Done::Catalog(meta_done)), std::time::Instant::now());

        let sources = state.catalog.view.search.sources.ready().expect("Spotify search results");
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].source, SourceKind::Spotify);
        assert_eq!(sources[0].id, "sp1");
        assert_eq!(backend.count("/v1/meta/search"), 0, "search used Spotify, not server");

        // Pressing the Spotify search result matches on the backend, resolves the track, and starts playback.
        let play_effects = external_command(
            &mut state,
            ExternalCmd::PlaySource { source: SourceKind::Spotify, id: "sp1".into(), video: false },
        );
        let match_job = external_job(play_effects);
        assert!(matches!(match_job, external::Job::Match { .. }));
        let imported = match_job.run().await;
        external_done(&mut state, imported);

        assert_eq!(
            state.playback.view.queue.current().map(|track| track.id),
            Some(track_id),
            "the matched track is now queued and playing"
        );
        assert_eq!(backend.count("/v1/meta/search"), 1);

        // Opening the Spotify album from Search also works anonymously.
        let album_sheet = state.catalog.view.search.playlists.ready().unwrap()[0].clone();
        let open_effects = external_command(&mut state, ExternalCmd::OpenPlaylist(album_sheet));
        let set_job = external_job(open_effects);
        assert!(matches!(set_job, external::Job::SpotifySet { .. }));
        let set_done = set_job.run().await;
        external_done(&mut state, set_done);
        assert_eq!(state.external.view.open.as_ref().and_then(|o| o.items.ready()).map(|i| i.len()), Some(1));

        // Switching the setting to Server routes Search back to the backend's /v1/meta/search.
        let mut updated = (*state.settings.view.config).clone();
        updated.catalog_source = CatalogSource::Server;
        state.apply(
            Input::Command(Command::Settings(SettingsCmd::Store(Box::new(updated)))),
            std::time::Instant::now(),
        );
        let effects = state.apply(
            Input::Command(Command::Catalog(CatalogCmd::Search("Mina".into()))),
            std::time::Instant::now(),
        );
        let meta_job = effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Run(effect::Job::Catalog(job @ crate::state::catalog::Job::Meta { .. })) => Some(job),
                _ => None,
            })
            .expect("server meta search job");
        let meta_done = meta_job.run().await;
        state.apply(Input::Done(effect::Done::Catalog(meta_done)), std::time::Instant::now());
        let sources = state.catalog.view.search.sources.ready().expect("Server search results");
        assert_eq!(sources[0].source, SourceKind::Deezer);
        assert_eq!(backend.count("/v1/meta/search"), 2);
    }

    #[tokio::test]
    async fn server_lossless_match_plays_without_resolve_and_prefetch_warms_audio() {
        let track_id = uuid::Uuid::from_u128(0xface_1055);
        let artist_id = uuid::Uuid::from_u128(0xface_1056);
        let server_search = format!(
            r#"{{"tracks":[{{
                "id":"{track_id}","title":"Se telefonando","track_no":1,
                "duration_ms":180000,"audio_format":"flac","downloadable":true,
                "has_video":false,"video_ready":false,"cover_url":null,
                "artist":{{"id":"{artist_id}","name":"Mina"}},"album":null,
                "licence":{{"kind":"external","attribution":""}},
                "created_at":"2026-01-01T00:00:00Z"
            }}],"artists":[],"albums":[]}}"#
        );
        let backend = fake_backend::start_routes(vec![
            ("GET /v1/catalog/search", server_search),
            ("GET /v1/meta/search", r#"{"tracks":[],"artists":[],"albums":[],"playlists":[]}"#.to_owned()),
        ])
        .await;
        let (mut state, dir) = liked_open(Some(backend.url.clone()), vec![song("a", "Se telefonando")]);

        // Prefetch resolves directly from the lossless server catalog and triggers Playback::Warm.
        let effects = external_command(
            &mut state,
            ExternalCmd::Prefetch { source: SourceKind::Spotify, id: "a".into() },
        );
        let job = external_job(effects);
        let done = job.run().await;
        let after = external_done(&mut state, done);
        assert!(
            after.iter().any(|e| matches!(
                e,
                Effect::Run(effect::Job::Playback(crate::state::playback::Job::Warm { track_id: id, .. }))
                    if *id == track_id
            )),
            "prefetch must warm audio head for instant playback: {after:?}"
        );
        assert!(
            !backend.hits().iter().any(|hit| hit.contains("/resolve")),
            "lossless server match skips /resolve"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Live end-to-end test against real Spotify (`open.spotify.com` + `api-partner.spotify.com`)
    /// paired with a local fake backend serving the matched track and stream URL: searches a real
    /// song via default anonymous Spotify, matches it with `matching::best`, resolves it, and
    /// verifies playback starts (`AudioOp::Play`).
    #[tokio::test]
    #[ignore = "live network check against open.spotify.com and api-partner.spotify.com"]
    async fn live_spotify_search_match_and_play_song() {
        use crate::command::CatalogCmd;
        use crate::config::CatalogSource;

        const TRACK_UUID: &str = "00000000-0000-0000-0000-000050071f1e";
        let track_id = uuid::Uuid::parse_str(TRACK_UUID).unwrap();
        let artist_id = uuid::Uuid::from_u128(0x5007_1f1f);
        let album_id = uuid::Uuid::from_u128(0x5007_1f20);

        // Serve a tiny valid PCM WAV so `Playback::Load` downloads and opens a real audio stream.
        let wav_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let wav_url = format!("http://{}/track.wav", wav_listener.local_addr().unwrap());
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut wav = Vec::with_capacity(44 + 4410);
            let data_len: u32 = 4410;
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36 + data_len).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
            wav.extend_from_slice(&1u16.to_le_bytes()); // mono
            wav.extend_from_slice(&44100u32.to_le_bytes());
            wav.extend_from_slice(&88200u32.to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&data_len.to_le_bytes());
            wav.resize(44 + data_len as usize, 0);
            loop {
                let Ok((mut sock, _)) = wav_listener.accept().await else { return };
                let wav = wav.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = sock.read(&mut buf).await;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: {}\r\naccept-ranges: bytes\r\nconnection: close\r\n\r\n",
                        wav.len()
                    );
                    let _ = sock.write_all(head.as_bytes()).await;
                    let _ = sock.write_all(&wav).await;
                });
            }
        });

        let meta_search = r#"{"tracks":[
            {"id":9001,"title":"Get Lucky (feat. Pharrell Williams and Nile Rodgers)","artist":{"id":10,"name":"Daft Punk"},"duration_ms":369626},
            {"id":9002,"title":"Get Lucky (Radio Edit) [feat. Pharrell Williams and Nile Rodgers]","artist":{"id":10,"name":"Daft Punk"},"duration_ms":247632}
        ],"artists":[],"albums":[],"playlists":[]}"#;
        let resolved_json = format!(
            r#"{{"album":null,"tracks":[{{
                "id":"{TRACK_UUID}","title":"Get Lucky (feat. Pharrell Williams and Nile Rodgers)","track_no":8,
                "duration_ms":369626,"audio_format":"wav","downloadable":true,
                "has_video":false,"video_ready":false,"cover_url":null,
                "artist":{{"id":"{artist_id}","name":"Daft Punk"}},
                "album":{{"id":"{album_id}","title":"Random Access Memories"}},
                "licence":{{"kind":"external","attribution":""}},
                "created_at":"2026-01-01T00:00:00Z"
            }}]}}"#
        );
        let stream_url = format!(
            r#"{{"kind":"stream","url":"{wav_url}","expires_at":"2099-01-01T00:00:00Z","format":"wav","quality":"lossless"}}"#
        );
        let backend = fake_backend::start_routes(vec![
            ("GET /v1/meta/search", meta_search.to_owned()),
            ("POST /v1/meta/tracks/9001/resolve", resolved_json),
            ("POST /v1/meta/tracks/9002/resolve", r#"{"album":null,"tracks":[]}"#.to_owned()),
            ("GET /v1/tracks/00000000-0000-0000-0000-000050071f1e/stream-url", stream_url),
        ])
        .await;

        let mut config = Config::default();
        assert_eq!(config.core.catalog_source, CatalogSource::Spotify);
        config.core.server = Some(backend.url.clone());
        let mut state = CoreState::new(config, None, 1);

        // 1. Live search on real Spotify (anonymous, default setting).
        let effects = state.apply(
            Input::Command(Command::Catalog(CatalogCmd::Search("Daft Punk Get Lucky".into()))),
            std::time::Instant::now(),
        );
        let meta_job = effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Run(effect::Job::Catalog(job @ crate::state::catalog::Job::Meta { .. })) => Some(job),
                _ => None,
            })
            .expect("Spotify meta search job");
        let t0 = std::time::Instant::now();
        let meta_done = meta_job.run().await;
        let elapsed = t0.elapsed();
        state.apply(Input::Done(effect::Done::Catalog(meta_done)), std::time::Instant::now());

        let sources = state.catalog.view.search.sources.ready().expect("live Spotify results");
        assert!(!sources.is_empty());
        let chosen = sources[0].clone();
        eprintln!(
            "LIVE SEARCH ({elapsed:?}): picked {} — {} (spotify id={}, ms={:?})",
            chosen.artist, chosen.title, chosen.id, chosen.duration_ms
        );

        // 2. Press the real Spotify track -> match against backend -> import -> queue & start playback.
        let play_effects = external_command(
            &mut state,
            ExternalCmd::PlaySource { source: SourceKind::Spotify, id: chosen.id.clone(), video: false },
        );
        let match_job = external_job(play_effects);
        let imported = match_job.run().await;
        let post_import = external_done(&mut state, imported);
        assert_eq!(state.playback.view.queue.current().map(|t| t.id), Some(track_id));

        // 3. Follow playback's stream-url job -> verify AudioOp::Load / Play effect is emitted.
        let stream_job = post_import
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Run(effect::Job::Playback(job)) => Some(job),
                _ => None,
            })
            .expect("playback stream-url job");
        let stream_done = stream_job.run().await;
        let play_audio_effects =
            state.apply(Input::Done(effect::Done::Playback(stream_done)), std::time::Instant::now());
        let has_audio_op = play_audio_effects.iter().any(|e| matches!(e, Effect::Audio(_)));
        assert!(has_audio_op, "expected Effect::Audio to start playback, got: {play_audio_effects:?}");
        eprintln!(
            "LIVE PLAY PIPELINE OK: queued {:?}, emitted Audio op!",
            state.playback.view.queue.current().map(|t| &t.title)
        );
    }
}
