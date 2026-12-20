//! A core's pump, a task on the bridge's thread: it waits on the core's `watch` (no polling: it
//! sleeps until the core publishes) and tells the listener which domains changed, comparing the
//! domain versions as `CoreModel::apply` does on the desktop. It ends when its core stops.
//!
//! It also gives the core the decoded cover of the current track, which the Android media session
//! wants in pixels (`PlaybackCmd::Artwork`); the desktop's MPRIS reads the address instead. And it
//! stops its core once the app has been hidden for `idle_stop` with nothing playing, no sign-in on
//! its way and no download running.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use psytify_core::Command;
use psytify_core::Snapshot;
use psytify_core::api::Track;
use psytify_core::command::{Artwork, PlaybackCmd};
use psytify_core::feed::Feed;
use psytify_core::player::PlaybackState;
use psytify_core::shared::Shared;
use psytify_core::snapshot::{
    CatalogEvent, CollabEvent, CoverPhase, DomainVersions, DownloadsEvent, LibraryView,
};
use tokio::sync::watch;

use crate::Inner;
use crate::account::AccountSnapshot;
use crate::connect::ConnectSnapshot;
use crate::dj::{self, DjSnapshot};
use crate::downloads::{self, DownloadsSnapshot, Shape};
use crate::home::HomeModel;
use crate::pages::{Changes, Route};
use crate::playback::{self, PlaybackSnapshot};
use crate::settings::SettingsSnapshot;
use crate::social::SocialMarks;
use crate::video::VideoSnapshot;
use crate::wrapped::WrappedSnapshot;

pub(crate) async fn run(
    inner: Weak<Inner>,
    generation: u64,
    mut changes: watch::Receiver<Arc<Snapshot>>,
    mut visible: watch::Receiver<bool>,
    idle_stop: Duration,
) {
    let mut pump = Pump {
        inner,
        seen: None,
        cover: None,
        events: Events::default(),
        cover_work: CoverSeen::Idle,
        shape: Shape::default(),
        notification: None,
        marks: None,
        settings: None,
        free: None,
        video: None,
        liked: None,
        dj: None,
        wrapped: None,
        connect: None,
        connect_liked: None,
        account: None,
        home_library: None,
        pages_library: None,
    };
    let mut deadline: Option<tokio::time::Instant> = None;
    loop {
        let snapshot = Arc::clone(&changes.borrow_and_update());
        if !pump.publish(&snapshot) {
            return;
        }
        let idle = !*visible.borrow_and_update() && !keeps_running(&snapshot);
        deadline = match (idle, deadline) {
            (false, _) => None,
            (true, None) => Some(tokio::time::Instant::now() + idle_stop),
            (true, armed) => armed,
        };
        tokio::select! {
            changed = changes.changed() => if changed.is_err() { return },
            changed = visible.changed() => if changed.is_err() { return },
            () = sleep_until(deadline) => {
                if let Some(inner) = pump.inner.upgrade() {
                    // A failed last write leaves the previous config.json whole; nobody to tell here.
                    let _ = inner.stop(Some(generation)).await;
                }
                return;
            }
        }
    }
}

/// Playing, or about to; a sign-in on its way, the browser's return included (the app is hidden
/// while the provider's page is open); or a download waiting or running: the core must not stop
/// under it.
fn keeps_running(snapshot: &Snapshot) -> bool {
    let auth = &snapshot.social.auth;
    matches!(snapshot.playback.state, PlaybackState::Playing | PlaybackState::Loading { .. })
        || auth.busy
        || auth.waiting.is_some()
        || snapshot.downloads.busy_count() > 0
}

async fn sleep_until(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// What the pump last saw of a playlist image change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CoverSeen {
    Idle,
    /// On its way to the server (`removing`: taking the image away).
    Busy {
        removing: bool,
    },
    /// Refused, and told to the person.
    Failed,
}

struct Pump {
    inner: Weak<Inner>,
    /// The versions last told to the listener; `None` before the first state of this core.
    seen: Option<DomainVersions>,
    /// The cover address last asked for the system, while a track is active.
    cover: Option<String>,
    /// The last events told to the app.
    events: Events,
    /// A playlist image as last seen.
    cover_work: CoverSeen,
    /// The downloads as the pages last saw them.
    shape: Shape,
    /// The notification of the downloads last told to the app.
    notification: Option<DownloadsSnapshot>,
    /// The jam marker and counts last told.
    marks: Option<SocialMarks>,
    /// The settings page last told.
    settings: Option<SettingsSnapshot>,
    /// The free space of the downloads folder, read when the downloads change.
    free: Option<u64>,
    /// The clip last told to the media slot.
    video: Option<VideoSnapshot>,
    /// The heart of the current track last told with the playback.
    liked: Option<bool>,
    /// The DJ last told: it follows the playback too (the track on air), so it is compared whole.
    dj: Option<DjSnapshot>,
    /// The year in listening last told.
    wrapped: Option<WrappedSnapshot>,
    /// LAN Connect state last told.
    connect: Option<ConnectSnapshot>,
    /// The liked list the Connect snapshot last read (its remote hearts follow it).
    connect_liked: Option<Shared<Track>>,
    /// The account snapshot last told.
    account: Option<AccountSnapshot>,
    /// The library fields (`feed`, `recent`) the Home last built from.
    home_library: Option<HomeLibrary>,
    /// The library snapshot last seen by open pages (ignoring `listened_ms`).
    pages_library: Option<Arc<LibraryView>>,
}

struct HomeLibrary {
    feed: Arc<Feed>,
    recent: Shared<Track>,
}

impl HomeLibrary {
    fn of(library: &LibraryView) -> Self {
        Self { feed: Arc::clone(&library.feed), recent: library.recent.clone() }
    }

    fn matches(&self, library: &LibraryView) -> bool {
        Arc::ptr_eq(&self.feed, &library.feed) && self.recent.same(&library.recent)
    }
}

fn library_pages_changed(prev: &LibraryView, next: &LibraryView) -> bool {
    !prev.playlists.same(&next.playlists)
        || !prev.liked.same(&next.liked)
        || !prev.recent.same(&next.recent)
        || !prev.followed.same(&next.followed)
        || !prev.saved_albums.same(&next.saved_albums)
        || !prev.stats.same(&next.stats)
        || prev.news_seen != next.news_seen
        || prev.unread_news != next.unread_news
        || !prev.search_history.same(&next.search_history)
        || !prev.excluded_taste_tracks.same(&next.excluded_taste_tracks)
        || !prev.excluded_taste_playlists.same(&next.excluded_taste_playlists)
        || !Arc::ptr_eq(&prev.feed, &next.feed)
}

/// The `seq` of the last event of each ring told to the app.
#[derive(Debug, Clone, Copy, Default)]
struct Events {
    catalog: u64,
    external: u64,
    social: u64,
    downloads: u64,
    jam: u64,
    connect: u64,
    collab: u64,
}

impl Pump {
    /// Tells the listener what changed in `snapshot`. `false` once the bridge is gone.
    fn publish(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        let Some(inner) = self.inner.upgrade() else { return false };
        // With a fixture on (debug builds), its social and jam views.
        let snapshot = &inner.dressed(Arc::clone(snapshot));
        let new = snapshot.versions;
        let first = self.seen.is_none();
        let old = self.seen.unwrap_or_default();
        self.seen = Some(new);

        let liked = playback::current_liked(&snapshot.playback, &snapshot.library);
        let heart = self.liked != Some(liked);
        self.liked = Some(liked);
        if first || old.playback != new.playback || heart {
            let queue_version = inner.queue().observe(&snapshot.playback.queue);
            let playback =
                PlaybackSnapshot::of(new.playback, queue_version, &snapshot.playback, liked, Instant::now());
            inner.listener().playback_changed(playback);
            let lyrics = inner.lyrics().observe(&snapshot.playback, first);
            if let Some(lyrics) = lyrics {
                inner.listener().lyrics_changed(lyrics);
            }
            if inner.system_media() {
                inner.media_queue(snapshot.playback.queue.current().is_some());
                self.ask_cover(&inner, snapshot);
            }
        }
        if first || old.playback != new.playback || old.video != new.video || old.settings != new.settings {
            let video = VideoSnapshot::of(
                &snapshot.playback,
                &snapshot.video,
                snapshot.settings.config.video_instead_of_lyrics,
            );
            if self.video.as_ref() != Some(&video) {
                self.video = Some(video.clone());
                inner.listener().video_changed(video);
            }
        }
        if first || old.dj != new.dj || old.playback != new.playback {
            let playing = dj::playing(&snapshot.playback);
            let dj = DjSnapshot::of(new.dj, &snapshot.dj, playing);
            if self.dj.as_ref() != Some(&dj) {
                self.dj = Some(dj.clone());
                inner.listener().dj_changed(dj);
            }
        }
        if first || old.wrapped != new.wrapped {
            let wrapped = WrappedSnapshot::of(new.wrapped, &snapshot.wrapped);
            if self.wrapped.as_ref() != Some(&wrapped) {
                self.wrapped = Some(wrapped.clone());
                inner.listener().wrapped_changed(wrapped);
            }
        }
        let connect_liked_changed =
            !self.connect_liked.as_ref().is_some_and(|liked| liked.same(&snapshot.library.liked));
        if first || old.connect != new.connect || connect_liked_changed {
            self.connect_liked = Some(snapshot.library.liked.clone());
            let connect =
                ConnectSnapshot::of(new.connect, &snapshot.connect, &snapshot.library, Instant::now());
            if self.connect.as_ref() != Some(&connect) {
                self.connect = Some(connect.clone());
                inner.listener().connect_changed(connect);
            }
        }
        let home_lib_changed =
            !self.home_library.as_ref().is_some_and(|deps| deps.matches(&snapshot.library));
        if first || old.catalog != new.catalog || old.mixes != new.mixes || home_lib_changed {
            self.home_library = Some(HomeLibrary::of(&snapshot.library));
            let version = inner.next_home_version();
            let (home, model) =
                HomeModel::build(version, &snapshot.catalog, &snapshot.library, &snapshot.mixes);
            *inner.home() = model;
            inner.listener().home_changed(home);
        }
        let progress = old.downloads != new.downloads;
        let shape = if first || progress {
            let shape = Shape::of(&snapshot.downloads);
            let changed = !shape.same(&self.shape);
            self.shape = shape;
            changed
        } else {
            false
        };
        if first || progress {
            let notification = DownloadsSnapshot::of(&snapshot.downloads);
            if self.notification.as_ref() != Some(&notification) {
                self.notification = Some(notification.clone());
                inner.listener().downloads_changed(notification);
            }
        }
        let lib_pages_changed = self.pages_library.as_ref().is_none_or(|prev| {
            !Arc::ptr_eq(prev, &snapshot.library) && library_pages_changed(prev, &snapshot.library)
        });
        if lib_pages_changed {
            self.pages_library = Some(Arc::clone(&snapshot.library));
        }
        let pages = old.catalog != new.catalog
            || lib_pages_changed
            || old.mixes != new.mixes
            || old.external != new.external
            || old.playback != new.playback
            || old.social != new.social
            || old.jam != new.jam
            || old.collab != new.collab
            || shape;
        if first || old.social != new.social {
            let account = AccountSnapshot::of(&snapshot.social);
            if self.account.as_ref() != Some(&account) {
                self.account = Some(account.clone());
                inner.listener().account_changed(account);
            }
        }
        if first || old.social != new.social || old.jam != new.jam {
            let marks = SocialMarks::of(snapshot);
            if self.marks != Some(marks) {
                self.marks = Some(marks);
                inner.listener().marks_changed(marks);
            }
        }
        if first || progress {
            self.free = downloads::free_bytes(&snapshot.downloads.folder);
        }
        let settings_read = old.settings != new.settings
            || old.playback != new.playback
            || old.social != new.social
            || progress;
        if first || settings_read {
            let settings = SettingsSnapshot::of(snapshot, self.free);
            if self.settings.as_ref() != Some(&settings) {
                self.settings = Some(settings.clone());
                inner.listener().settings_changed(settings);
            }
        }
        if first || pages || progress {
            let open = inner.pages().live();
            let changes = Changes { pages, progress };
            for page in open {
                page.refresh(&inner, snapshot, first, changes);
            }
        }
        self.tell(&inner, snapshot, first);
        true
    }

    /// The events since the last ones told: notices, and the artist page to open once a catalogue
    /// artist is on the server. A new core starts from its latest events: nothing is told twice.
    fn tell(&mut self, inner: &Arc<Inner>, snapshot: &Snapshot, first: bool) {
        let latest = Events {
            catalog: snapshot.catalog.events.back().map_or(0, |raised| raised.seq),
            external: snapshot.external.events.back().map_or(0, |raised| raised.seq),
            social: snapshot.social.events.back().map_or(0, |raised| raised.seq),
            downloads: snapshot.downloads.events.back().map_or(0, |raised| raised.seq),
            jam: snapshot.jam.events.back().map_or(0, |raised| raised.seq),
            connect: snapshot.connect.events.back().map_or(0, |raised| raised.seq),
            collab: snapshot.collab.events.back().map_or(0, |raised| raised.seq),
        };
        if first {
            self.events = latest;
            return;
        }
        let seen = self.events;
        let listener = inner.listener();
        for raised in snapshot.catalog.events.iter().filter(|raised| raised.seq > seen.catalog) {
            match &raised.event {
                CatalogEvent::MetaArtistOpened(id) => listener.open(Route::artist(*id)),
                CatalogEvent::MetaArtistFailed(error) | CatalogEvent::LibraryPageFailed(error) => {
                    listener.notice(error.to_string(), true);
                }
                CatalogEvent::Replaced(_) | CatalogEvent::Prefetched(_) => {}
            }
        }
        for raised in snapshot.external.events.iter().filter(|raised| raised.seq > seen.external) {
            if let Some(message) = raised.event.message() {
                listener.notice(message, raised.event.is_error());
            }
        }
        // Jam invites are notices too; the Jam page lists them with Entra and Ignora.
        for raised in snapshot.social.events.iter().filter(|raised| raised.seq > seen.social) {
            listener.notice(raised.event.message(), raised.event.is_error());
        }
        for raised in snapshot.jam.events.iter().filter(|raised| raised.seq > seen.jam) {
            listener.notice(raised.event.message(), raised.event.is_error());
        }
        for raised in snapshot.connect.events.iter().filter(|raised| raised.seq > seen.connect) {
            listener.notice(raised.event.message(), raised.event.is_error());
        }
        for raised in snapshot.collab.events.iter().filter(|raised| raised.seq > seen.collab) {
            match &raised.event {
                CollabEvent::Accepted { playlist_id, .. } => {
                    listener.notice(raised.event.message(), false);
                    listener.open(Route::Playlist { id: playlist_id.to_string() });
                }
                CollabEvent::InviteReady { url, .. } => {
                    listener.notice(format!("Link invito pronto: {url}"), false);
                }
                // The share site returned the playlist's named link: show it in a dialog so the user
                // can copy the slug URL to the clipboard with one tap (`Tap::Copy`).
                CollabEvent::Shared { url, .. } => {
                    let view = inner.open_dialog(crate::dialog::Request::ShareLink { url: url.clone() });
                    listener.show_dialog(view);
                }
                // A link with the playlist's name in it was looked up: it opens like the one with its id.
                // One's own playlist (or the copy of one joined) opens editable, as with the id link.
                CollabEvent::PlaylistResolved { handle, id, local } => {
                    let own = local
                        .iter()
                        .chain([id])
                        .find(|candidate| snapshot.library.playlists.iter().any(|p| p.id == **candidate));
                    match own {
                        Some(own) => listener.open(Route::Playlist { id: own.to_string() }),
                        None => listener
                            .open(Route::FriendPlaylist { handle: handle.clone(), id: id.to_string() }),
                    }
                }
                // An invite was looked up: the person is asked (a dialog), unless already in.
                CollabEvent::InvitePreviewed(preview) => match preview.joined_as {
                    Some(local) => {
                        listener.notice("Fai già parte di questa playlist.".to_owned(), false);
                        listener.open(Route::Playlist { id: local.to_string() });
                    }
                    None => {
                        let view = inner
                            .open_dialog(crate::dialog::Request::JoinCollab { preview: preview.clone() });
                        listener.show_dialog(view);
                    }
                },
                other => listener.notice(other.message(), other.is_error()),
            }
        }
        self.tell_cover(inner, snapshot);
        for raised in snapshot.downloads.events.iter().filter(|raised| raised.seq > seen.downloads) {
            match &raised.event {
                DownloadsEvent::UpdateSaved(path) => listener.install_update(path.display().to_string()),
                DownloadsEvent::UpdateOffered { tag, notify: true } => listener.update_offered(tag.clone()),
                _ => {}
            }
            if let Some((text, error)) = downloads::notice(&raised.event) {
                listener.notice(text, error);
            }
        }
        self.events = latest;
    }

    /// A playlist's image: the server's refusal is told once and cleared, and the end of a change that was
    /// on its way is told as done (the page shows «Carico l'immagine…» in between).
    fn tell_cover(&mut self, inner: &Arc<Inner>, snapshot: &Snapshot) {
        let listener = inner.listener();
        let phase = snapshot.social.cover.as_ref().map(|work| &work.phase);
        match phase {
            Some(CoverPhase::Uploading) => self.cover_work = CoverSeen::Busy { removing: false },
            Some(CoverPhase::Removing) => self.cover_work = CoverSeen::Busy { removing: true },
            Some(CoverPhase::Failed(error)) => {
                // Snapshots keep coming until the core has cleared it: tell it once.
                if self.cover_work != CoverSeen::Failed {
                    self.cover_work = CoverSeen::Failed;
                    listener.notice(error.to_string(), true);
                    inner.send(Command::Social(psytify_core::command::SocialCmd::DismissCoverError));
                }
            }
            None => {
                if let CoverSeen::Busy { removing } = self.cover_work {
                    let text = if removing {
                        "Immagine della playlist rimossa"
                    } else {
                        "Immagine della playlist aggiornata"
                    };
                    listener.notice(text.to_owned(), false);
                }
                self.cover_work = CoverSeen::Idle;
            }
        }
    }

    /// When the active track changes, asks the core for its cover and hands the pixels back to it.
    fn ask_cover(&mut self, inner: &Arc<Inner>, snapshot: &Snapshot) {
        let playback = &snapshot.playback;
        let url = playback.queue.current().filter(|_| playback.is_active()).and_then(|t| t.cover_url.clone());
        if url == self.cover {
            return;
        }
        self.cover.clone_from(&url);
        let Some(url) = url else { return };
        let Some(answer) = inner.artwork(url.clone()) else { return };
        let inner = Arc::downgrade(inner);
        tokio::spawn(async move {
            let Ok(Some(pixels)) = answer.await else { return };
            if let Some(inner) = inner.upgrade() {
                let art = Artwork { url, side: pixels.side, rgba: pixels.rgba };
                // Only to the core that runs: a cover that arrives after a stop does not restart it.
                inner.current(|core| core.send(Command::Playback(PlaybackCmd::Artwork(Box::new(art)))));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listened_ms_only_changes_skip_home_and_page_publishes() {
        let base = LibraryView::default();
        let home_deps = HomeLibrary::of(&base);
        let with_listen = LibraryView { listened_ms: 15_000, ..base.clone() };
        assert!(home_deps.matches(&with_listen));
        assert!(!library_pages_changed(&base, &with_listen));

        let with_news = LibraryView { unread_news: 1, ..base.clone() };
        assert!(library_pages_changed(&base, &with_news));
    }

    #[test]
    fn taste_exclusions_reach_the_open_pages() {
        let base = LibraryView::default();
        let id = uuid::Uuid::from_u128(5);
        let track_excluded = LibraryView { excluded_taste_tracks: vec![id].into(), ..base.clone() };
        assert!(library_pages_changed(&base, &track_excluded));
        let playlist_excluded = LibraryView { excluded_taste_playlists: vec![id].into(), ..base.clone() };
        assert!(library_pages_changed(&base, &playlist_excluded));
        assert!(!library_pages_changed(&track_excluded, &track_excluded.clone()));
    }
}
