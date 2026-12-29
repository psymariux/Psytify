//! The Home as shelves of tiles, built from the catalogue's Home sections and the feed the library
//! derives from them (`LibraryView::feed`), in the order of the phone Home. The
//! app draws the tiles; what a tap does is decided here ([`HomeModel::activate`]), with the rules of
//! the phone Home: an album opens its page, a single plays (or pauses if it is the current
//! track), a mix opens its page, a track plays its shelf from there.
//!
//! «Creati per te» is the core's personal mixes (`Snapshot::mixes`, D-037), not the feed's «Mix di …»: those
//! needed plays of an artist and the catalogue's recent tracks, so a new listener, or one offline, saw no mix
//! at all, while the personal mixes are made of what was listened to, liked, followed or fetched and need no
//! server. The shelf is built from them alone, so it is there in every [`HomeStatus`].

use std::sync::Arc;

use psytify_core::api::{AlbumSummary, Track};
use psytify_core::catalog::Load;
use psytify_core::command::PlaybackCmd;
use psytify_core::feed::{Feed, Opens, Release};
use psytify_core::mixes::PersonalMix;
use psytify_core::player::PlaybackState;
use psytify_core::shared::Shared;
use psytify_core::snapshot::{CatalogView, LibraryView, PlaybackView};
use uuid::Uuid;

use crate::pages::mix;
use crate::pages::{Route, SourceRef};

/// The latest releases in «Aggiunti di recente».
const RELEASES: usize = 16;
/// The releases of followed artists in «Dai tuoi artisti».
const NEWS: usize = 12;
/// The last tracks listened to in «Ascoltati di recente».
const LISTENED: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShelfKind {
    Releases,
    News,
    /// «Creati per te»: the personal mixes. A tile's `badge` is its mono kicker («01 · DAILY MIX»), its
    /// `title` the name and its `subtitle` the artists; a tap opens the mix's page.
    Mixes,
    Listened,
    Albums,
    Alphabetical,
}

/// One cover on a shelf.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Tile {
    /// Stable within the shelf: the app keys its list items with it.
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
    /// «Nuova uscita · 04.12.2026»: only for a release that is really new, with its original release date.
    /// On a mix tile (`ShelfKind::Mixes`) it is the mono kicker instead («01 · DAILY MIX»).
    /// The first tile of «Aggiunti di recente» (the phone's hero, the feed's feature) says «Scelto per te»
    /// when it is not new. `None` for everything else, including old music added to the catalogue recently.
    #[uniffi(default = None)]
    pub badge: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Shelf {
    pub kind: ShelfKind,
    pub title: String,
    pub tiles: Vec<Tile>,
}

/// How the catalogue part of the Home is doing. Shelves that do not need the server (what was
/// listened to) are there in every state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum HomeStatus {
    Loading,
    Ready,
    /// The server answered with an empty catalogue.
    Empty {
        message: String,
    },
    /// «Riprova» sends `HomeAction::Retry`.
    Failed {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HomeSnapshot {
    /// Grows with every rebuild; `PsytifyCore::activate_home` takes it back to ignore stale taps.
    pub version: u64,
    pub status: HomeStatus,
    pub shelves: Vec<Shelf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HomeAction {
    /// The Home is shown: load it if it is not there, rebuild the feed if the listens changed.
    Ensure,
    /// «Riprova»: reload from the network.
    Retry,
}

/// What a tap on a tile does.
#[derive(Debug, Clone)]
pub(crate) enum HomeTap {
    Play(PlaybackCmd),
    Open(Route),
}

/// What a tile plays.
#[derive(Debug, Clone)]
enum Target {
    /// Boxed: a release (with what the backend's list says of it) is much larger than the other targets.
    Release(Box<Release>),
    Album(Uuid),
    /// A personal mix, by its id.
    Mix(String),
    Listened(usize),
    Alphabetical(usize),
}

/// The shelves as built, kept by the bridge to resolve a tap.
#[derive(Debug, Default)]
pub(crate) struct HomeModel {
    version: u64,
    shelves: Vec<Vec<Target>>,
    listened: Shared<Track>,
    alphabetical: Option<Arc<[Track]>>,
}

impl HomeModel {
    /// The Home for these views. `version` is the bridge's counter, not a core version.
    pub(crate) fn build(
        version: u64,
        catalog: &CatalogView,
        library: &LibraryView,
        mixes: &[PersonalMix],
    ) -> (HomeSnapshot, Self) {
        let mut shelves = Vec::new();
        let mut model = Self { version, listened: library.recent.clone(), ..Self::default() };
        let feed: &Feed = &library.feed;
        let mut push = |kind: ShelfKind, title: &str, tiles: Vec<(Tile, Target)>| {
            if tiles.is_empty() {
                return;
            }
            let (tiles, targets): (Vec<Tile>, Vec<Target>) = tiles.into_iter().unzip();
            shelves.push(Shelf { kind, title: title.to_owned(), tiles });
            model.shelves.push(targets);
        };

        // The phone's hero is the first tile of this shelf: the feed's feature leads it, with its kicker.
        let lead = feed.feature.as_ref();
        let rest = feed.releases.iter().filter(|release| lead.is_none_or(|lead| lead.id != release.id));
        let mut shelf = releases(lead.into_iter().chain(rest), RELEASES);
        if let (Some(lead), Some((tile, _))) = (lead, shelf.first_mut()) {
            tile.badge = Some(feature_kicker(lead));
        }
        push(ShelfKind::Releases, "Aggiunti di recente", shelf);
        // Right after the hero's shelf, whatever the server said: the mixes do not need it.
        push(ShelfKind::Mixes, "Creati per te", mix_tiles(mixes));
        push(ShelfKind::News, "Dai tuoi artisti", releases(feed.news.iter(), NEWS));
        let listened = library.recent.iter().take(LISTENED).enumerate();
        push(
            ShelfKind::Listened,
            "Ascoltati di recente",
            listened.map(|(index, track)| (track_tile(track), Target::Listened(index))).collect(),
        );
        if let Load::Ready(albums) = &catalog.home.albums {
            push(ShelfKind::Albums, "Album", albums.iter().map(album_tile).collect());
        }
        if let Load::Ready(tracks) = &catalog.home.alphabetical {
            model.alphabetical = Some(Arc::clone(tracks));
            let tiles = tracks.iter().enumerate();
            push(
                ShelfKind::Alphabetical,
                "Dalla A alla Z",
                tiles.map(|(index, track)| (track_tile(track), Target::Alphabetical(index))).collect(),
            );
        }

        let status = match &catalog.home.recent {
            Load::Idle | Load::Loading => HomeStatus::Loading,
            Load::Failed(err) => HomeStatus::Failed { message: err.to_string() },
            Load::Ready(tracks) if tracks.is_empty() => {
                HomeStatus::Empty { message: "Il catalogo non ha ancora brani pubblicati.".into() }
            }
            Load::Ready(_) => HomeStatus::Ready,
        };
        (HomeSnapshot { version, status, shelves }, model)
    }

    /// What a tap on tile `tile` of shelf `shelf` does, built for Home `version`. `None` for a tap
    /// on a Home that has been rebuilt since, or on a tile that is not there.
    pub(crate) fn activate(
        &self,
        version: u64,
        shelf: usize,
        tile: usize,
        playback: &PlaybackView,
    ) -> Option<HomeTap> {
        if version != self.version {
            return None;
        }
        let current = playback.queue.current().filter(|_| !matches!(playback.state, PlaybackState::Stopped));
        let command = match self.shelves.get(shelf)?.get(tile)? {
            Target::Release(release) => match release.opens()? {
                Opens::Album(id) => return Some(HomeTap::Open(Route::album(id))),
                // An official album of the backend's list: its official album page, which plays it through
                // the official catalogue's resolve flow.
                Opens::Official(playlist) => {
                    return Some(HomeTap::Open(Route::Source { source: SourceRef::of(&playlist) }));
                }
                Opens::Track(single) => play_in(Arc::from([single.clone()]), 0, current)?,
            },
            Target::Album(id) => return Some(HomeTap::Open(Route::album(*id))),
            Target::Mix(id) => return Some(HomeTap::Open(Route::mix(id))),
            Target::Listened(index) => {
                let list: Arc<[Track]> = Arc::from(&self.listened[..self.listened.len().min(LISTENED)]);
                play_in(list, *index, current)?
            }
            Target::Alphabetical(index) => play_in(Arc::clone(self.alphabetical.as_ref()?), *index, current)?,
        };
        Some(HomeTap::Play(command))
    }
}

/// Plays `list` from `start`, or pauses and resumes if that track is the current one.
fn play_in(list: Arc<[Track]>, start: usize, current: Option<&Track>) -> Option<PlaybackCmd> {
    let chosen = list.get(start)?;
    if current.is_some_and(|track| track.id == chosen.id) {
        return Some(PlaybackCmd::Toggle);
    }
    Some(PlaybackCmd::Play { tracks: list, start })
}

/// The kicker over the Home's feature: «Nuova uscita» with its original date only for a really new release
/// (`novelty`); otherwise a neutral «Scelto per te», never «new». Pure.
pub(crate) fn feature_kicker(release: &Release) -> String {
    match release.new_on() {
        Some(date) => format!("Nuova uscita · {}", date.dotted()),
        None => "Scelto per te".to_owned(),
    }
}

fn releases<'a>(releases: impl Iterator<Item = &'a Release>, limit: usize) -> Vec<(Tile, Target)> {
    releases
        .take(limit)
        .map(|release| {
            let tile = Tile {
                key: format!("release:{}", release.id),
                title: release.title.clone(),
                subtitle: format!("{} · {}", release.kind_label(), release.artist.name),
                cover_url: release.cover_url.clone(),
                badge: release.new_on().map(|date| format!("Nuova uscita · {}", date.dotted())),
            };
            (tile, Target::Release(Box::new(release.clone())))
        })
        .collect()
}

/// The tiles of «Creati per te»: the mix's lead picture (none makes the app's typographic card), its name, the
/// artists and the kicker with its number as listed.
fn mix_tiles(mixes: &[PersonalMix]) -> Vec<(Tile, Target)> {
    mixes
        .iter()
        .enumerate()
        .map(|(at, mix)| {
            let tile = Tile {
                key: format!("mix:{}", mix.id),
                title: mix.title.clone(),
                subtitle: mix.subtitle.clone(),
                cover_url: mix::lead(mix),
                badge: Some(mix::kicker(at + 1, mix.kind.badge())),
            };
            (tile, Target::Mix(mix.id.clone()))
        })
        .collect()
}

fn track_tile(track: &Track) -> Tile {
    Tile {
        key: format!("track:{}", track.id),
        title: track.title.clone(),
        subtitle: track.artist.name.clone(),
        cover_url: track.cover_url.clone(),
        badge: None,
    }
}

fn album_tile(album: &AlbumSummary) -> (Tile, Target) {
    let tile = Tile {
        key: format!("album:{}", album.id),
        title: album.title.clone(),
        subtitle: album.artist.name.clone(),
        cover_url: album.cover_url.clone(),
        badge: None,
    };
    (tile, Target::Album(album.id))
}

#[cfg(test)]
mod tests {
    use psytify_core::api::Page;
    use psytify_core::api::models::{AlbumRef, ArtistRef};
    use psytify_core::command::{CatalogCmd, Command, LibraryCmd, Resource};
    use psytify_core::config::Config;
    use psytify_core::error::AppError;
    use psytify_core::player::Queue;
    use psytify_core::testing::{LocalCore, Section};

    use super::*;
    use crate::test_support::track;

    fn page<T>(items: Vec<T>) -> Page<T> {
        Page { items, limit: 50, offset: 0, next_offset: None }
    }

    fn album_track(n: u128, album: u128) -> Track {
        let mut track = track(n);
        track.album = Some(AlbumRef { id: Uuid::from_u128(album), title: format!("Album {album}") });
        track
    }

    fn album(n: u128) -> AlbumSummary {
        AlbumSummary {
            id: Uuid::from_u128(n),
            title: format!("Album {n}"),
            released_on: None,
            artist: ArtistRef::new(Uuid::from_u128(1), "Artist"),
            track_count: 3,
            cover_url: None,
        }
    }

    /// A core whose Home has loaded: two tracks of one album and a single, two albums, A to Z.
    fn loaded() -> LocalCore {
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        core.home_loaded(Section::Recent, Ok(page(vec![album_track(1, 50), album_track(2, 50), track(3)])));
        core.home_loaded(Section::Alphabetical, Ok(page(vec![track(3), album_track(1, 50)])));
        core.home_albums_loaded(Ok(page(vec![album(50), album(60)])));
        core
    }

    fn build(core: &LocalCore) -> (HomeSnapshot, HomeModel) {
        let snapshot = core.snapshot();
        HomeModel::build(1, &snapshot.catalog, &snapshot.library, &snapshot.mixes)
    }

    fn playing(tracks: Vec<Track>, start: usize) -> PlaybackView {
        let mut queue = Queue::default();
        queue.replace(tracks, start, 1);
        PlaybackView { state: PlaybackState::Playing, queue: Arc::new(queue), ..PlaybackView::default() }
    }

    #[test]
    fn before_the_server_answers_the_home_is_loading_with_no_shelves() {
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        let (home, _) = build(&core);
        assert_eq!(home.status, HomeStatus::Loading);
        assert!(home.shelves.is_empty());
    }

    #[test]
    fn a_failure_is_shown_with_its_message() {
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        core.home_loaded(Section::Recent, Err(AppError::Network));
        let (home, _) = build(&core);
        assert_eq!(home.status, HomeStatus::Failed { message: AppError::Network.to_string() });
    }

    #[test]
    fn an_empty_catalogue_says_so() {
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        core.home_loaded(Section::Recent, Ok(page(Vec::new())));
        let (home, _) = build(&core);
        assert!(matches!(home.status, HomeStatus::Empty { .. }));
    }

    #[test]
    fn a_loaded_home_has_the_phone_shelves_in_order() {
        let kinds = |home: &HomeSnapshot| home.shelves.iter().map(|shelf| shelf.kind).collect::<Vec<_>>();
        let mut core = loaded();
        let (home, _) = build(&core);
        assert_eq!(home.status, HomeStatus::Ready);
        // The mixes are made of the listener's artists: with no plays, likes or follows there are none.
        assert_eq!(kinds(&home), [ShelfKind::Releases, ShelfKind::Albums, ShelfKind::Alphabetical]);
        for liked in [album_track(1, 50), album_track(2, 50), track(3)] {
            core.send(Command::library(LibraryCmd::ToggleLike(liked)));
        }
        let (home, _) = build(&core);
        assert_eq!(
            kinds(&home),
            [ShelfKind::Releases, ShelfKind::Mixes, ShelfKind::Albums, ShelfKind::Alphabetical]
        );
        let releases = &home.shelves[0];
        assert_eq!(releases.title, "Aggiunti di recente");
        // The two tracks of album 50 are one release; the single is another.
        assert_eq!(releases.tiles.len(), 2);
        assert!(releases.tiles.iter().any(|tile| tile.subtitle.starts_with("Album · ")));
        assert!(releases.tiles.iter().any(|tile| tile.subtitle.starts_with("Singolo · ")));
        let keys: std::collections::HashSet<&str> = releases.tiles.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys.len(), releases.tiles.len(), "keys are unique within a shelf");
    }

    /// A core whose Home has the recent tracks `recent`.
    fn with_recent(recent: Vec<Track>) -> LocalCore {
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        core.home_loaded(Section::Recent, Ok(page(recent)));
        core
    }

    #[test]
    fn only_a_really_new_release_gets_the_badge_with_its_original_date() {
        let today = psytify_core::novelty::ReleaseDate::today();
        let fresh = today.plus_days(-5);
        // OK Computer: released in 1997, in the catalogue since yesterday.
        let mut old = album_track(1, 50);
        old.released_on = Some("1997-05-21".into());
        old.created_at = format!("{}T10:00:00Z", today.plus_days(-1).iso());
        let mut new = album_track(2, 60);
        new.released_on = Some(fresh.iso());
        new.created_at = format!("{}T10:00:00Z", today.plus_days(-9).iso());
        // A remaster stamped with a fresh date and no original date is not new either.
        let mut remaster = album_track(3, 70);
        remaster.album = Some(AlbumRef { id: Uuid::from_u128(70), title: "Disco (2011 Remaster)".into() });
        remaster.released_on = Some(fresh.iso());
        let undated = track(4);
        let (home, _) = build(&with_recent(vec![old, new, remaster, undated]));
        let tiles = &home.shelves[0].tiles;
        assert_eq!(tiles.len(), 4);
        let want = format!("Nuova uscita · {}", fresh.dotted());
        assert_eq!(
            tiles[0].badge.as_deref(),
            Some(want.as_str()),
            "the new one leads, with the date it came out"
        );
        assert!(tiles[1..].iter().all(|tile| tile.badge.is_none()), "{tiles:?}");
    }

    #[test]
    fn with_nothing_new_the_hero_tile_is_chosen_for_you_and_never_called_new() {
        let today = psytify_core::novelty::ReleaseDate::today();
        let mut old = album_track(1, 50);
        old.released_on = Some("1997-05-21".into());
        old.created_at = format!("{}T10:00:00Z", today.plus_days(-1).iso());
        let (home, _) = build(&with_recent(vec![old]));
        let tiles = &home.shelves[0].tiles;
        assert_eq!(tiles[0].badge.as_deref(), Some("Scelto per te"));
    }

    /// The backend's new releases reach the phone Home through the core's feed. The list is the production
    /// server's answer (official catalogue ids), with its dates moved to this week so the test does not age:
    /// a release known only from the list leads with its badge and opens on its official album page (which
    /// plays it through the resolve flow); an old classic in the list never shows; without the list (an older
    /// server's 404) the shelf is the recent tracks alone.
    #[test]
    fn the_backends_new_releases_lead_the_phone_home_and_open_their_official_album() {
        use psytify_core::api::NewReleases;
        use psytify_core::api::releases::PRODUCTION_SAMPLE;
        use psytify_core::config::FollowedArtist;
        use psytify_core::testing::PendingJob;

        let today = psytify_core::novelty::ReleaseDate::today();
        let mut list = NewReleases::parse(&serde_json::from_str(PRODUCTION_SAMPLE).unwrap()).unwrap();
        list.items[0].released_on = Some(today.plus_days(-2).iso());
        list.items[1].released_on = Some(today.plus_days(-3).iso());
        let mut classic = list.items[1].clone();
        classic.id = psytify_core::api::ListedId::Official(42);
        classic.title = "Vecchio classico".into();
        classic.released_on = Some("1984-02-10".into());
        list.items.push(classic);

        let mut core = LocalCore::new(Config::default(), 1);
        let followed = FollowedArtist { id: Uuid::from_u128(77), name: "Seguita".into(), cover_url: None };
        core.send(Command::library(LibraryCmd::ToggleFollow(followed)));
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        let ticket = core
            .take_jobs()
            .into_iter()
            .find_map(|job| match job {
                PendingJob::HomeReleases { ticket, artists } => {
                    assert_eq!(artists, [Uuid::from_u128(77).to_string()], "the followed artist is sent");
                    Some(ticket)
                }
                _ => None,
            })
            .expect("the new releases are asked with the Home");
        core.home_loaded(Section::Recent, Ok(page(vec![album_track(1, 50), track(3)])));
        core.releases_loaded(ticket, Ok(list));
        let (home, model) = build(&core);
        let tiles = &home.shelves[0].tiles;
        let album_ix = tiles[..2]
            .iter()
            .position(|t| t.title == "Rien à prouver")
            .expect("Rien à prouver leads the shelf");
        let single_ix =
            tiles[..2].iter().position(|t| t.title == "Bellissima").expect("Bellissima leads the shelf");
        assert_ne!(album_ix, single_ix);
        assert_eq!(tiles[album_ix].subtitle, "Album · Jul");
        let want = format!("Nuova uscita · {}", today.plus_days(-2).dotted());
        assert_eq!(tiles[album_ix].badge.as_deref(), Some(want.as_str()));
        assert_eq!(tiles[single_ix].subtitle, "Singolo · Jul");
        assert!(tiles.iter().all(|tile| tile.title != "Vecchio classico"), "{tiles:?}");
        let opened = model.activate(1, 0, album_ix, &PlaybackView::default());
        assert!(
            matches!(&opened, Some(HomeTap::Open(Route::Source { source })) if source.id == "album/1158800201"),
            "it opens on its official album page: {opened:?}"
        );

        // An older server: a 404, and the shelf is the recent tracks alone.
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        let ticket = core
            .take_jobs()
            .into_iter()
            .find_map(|job| match job {
                PendingJob::HomeReleases { ticket, .. } => Some(ticket),
                _ => None,
            })
            .unwrap();
        core.home_loaded(Section::Recent, Ok(page(vec![album_track(1, 50), track(3)])));
        let not_found = AppError::Api { status: 404, code: "not_found".into(), message: String::new() };
        core.releases_loaded(ticket, Err(not_found));
        let (home, _) = build(&core);
        assert_eq!(home.status, HomeStatus::Ready, "nothing on screen says the list is missing");
        assert_eq!(home.shelves[0].tiles.len(), 2);
    }

    fn played(tap: Option<HomeTap>) -> Option<PlaybackCmd> {
        match tap {
            Some(HomeTap::Play(command)) => Some(command),
            _ => None,
        }
    }

    #[test]
    fn an_album_opens_its_page_and_a_single_plays_or_pauses() {
        let (home, model) = build(&loaded());
        let idle = PlaybackView::default();
        let album_at =
            home.shelves[0].tiles.iter().position(|t| t.subtitle.starts_with("Album")).unwrap_or(9);
        let single_at =
            home.shelves[0].tiles.iter().position(|t| t.subtitle.starts_with("Singolo")).unwrap_or(9);
        assert!(
            matches!(model.activate(1, 0, album_at, &idle), Some(HomeTap::Open(route)) if route == Route::album(Uuid::from_u128(50)))
        );
        match played(model.activate(1, 0, single_at, &idle)) {
            Some(PlaybackCmd::Play { tracks, start: 0 }) => assert_eq!(tracks[0].id, Uuid::from_u128(3)),
            other => panic!("unexpected {other:?}"),
        }
        let single = playing(vec![track(3)], 0);
        assert!(matches!(played(model.activate(1, 0, single_at, &single)), Some(PlaybackCmd::Toggle)));
        let albums = home.shelves.iter().position(|s| s.kind == ShelfKind::Albums).unwrap_or(9);
        assert!(matches!(model.activate(1, albums, 1, &idle), Some(HomeTap::Open(Route::Album { .. }))));
    }

    #[test]
    fn an_a_to_z_tile_plays_the_whole_shelf_from_it() {
        let (home, model) = build(&loaded());
        let shelf = home.shelves.iter().position(|s| s.kind == ShelfKind::Alphabetical).unwrap_or(9);
        match played(model.activate(1, shelf, 1, &PlaybackView::default())) {
            Some(PlaybackCmd::Play { tracks, start: 1 }) => assert_eq!(tracks.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
        let current = playing(vec![album_track(1, 50)], 0);
        assert!(matches!(played(model.activate(1, shelf, 1, &current)), Some(PlaybackCmd::Toggle)));
    }

    #[test]
    fn stale_or_missing_taps_do_nothing() {
        let (_, model) = build(&loaded());
        let idle = PlaybackView::default();
        assert!(model.activate(2, 0, 0, &idle).is_none(), "a Home rebuilt since");
        assert!(model.activate(1, 40, 0, &idle).is_none());
        assert!(model.activate(1, 0, 40, &idle).is_none());
    }

    #[test]
    fn listened_tracks_have_their_shelf_without_the_server() {
        let mut core = LocalCore::new(Config::default(), 1);
        core.send(Command::library(LibraryCmd::RememberListen(track(7))));
        let (home, model) = build(&core);
        let shelf = home.shelves.iter().position(|s| s.kind == ShelfKind::Listened);
        assert_eq!(shelf.map(|at| home.shelves[at].tiles.len()), Some(1));
        let at = shelf.unwrap_or(9);
        assert!(matches!(
            played(model.activate(1, at, 0, &PlaybackView::default())),
            Some(PlaybackCmd::Play { .. })
        ));
    }

    /// A core that has only been listened to: six liked tracks, no catalogue loaded and no plays at all.
    fn only_liked() -> LocalCore {
        let mut core = LocalCore::new(Config::default(), 1);
        for n in 1..=6 {
            core.send(Command::library(LibraryCmd::ToggleLike(track(n))));
        }
        core
    }

    /// The cause of the phone's missing mixes: the feed's «Mix di …» are one per most played artist and the
    /// feed is empty without the catalogue, so a listener with no plays, or with the server out of reach, had
    /// none. The personal mixes are made of what is on the device and are there in every state.
    #[test]
    fn the_mixes_shelf_is_there_without_plays_and_without_the_catalogue() {
        let core = only_liked();
        let snapshot = core.snapshot();
        assert!(snapshot.library.feed.mixes.is_empty(), "the old shelf's source: no plays, no catalogue");
        let (home, _) = build(&core);
        assert_eq!(home.status, HomeStatus::Loading, "the catalogue has not answered");
        let shelf = home.shelves.iter().find(|shelf| shelf.kind == ShelfKind::Mixes).expect("the mixes");
        assert_eq!(shelf.title, "Creati per te");
        assert_eq!(shelf.tiles.len(), snapshot.mixes.len());
        // And with the server's failure on top of it.
        let mut failed = only_liked();
        failed.send(Command::Catalog(CatalogCmd::Ensure(Resource::Home)));
        failed.home_loaded(Section::Recent, Err(AppError::Network));
        let (home, _) = build(&failed);
        assert!(matches!(home.status, HomeStatus::Failed { .. }));
        assert!(home.shelves.iter().any(|shelf| shelf.kind == ShelfKind::Mixes));
    }

    #[test]
    fn a_mix_tile_has_the_kicker_the_lead_cover_and_opens_the_mix_page() {
        let core = only_liked();
        let snapshot = core.snapshot();
        let (home, model) = build(&core);
        let at = home.shelves.iter().position(|shelf| shelf.kind == ShelfKind::Mixes).unwrap_or(9);
        let tiles = &home.shelves[at].tiles;
        let first = &snapshot.mixes[0];
        assert_eq!(first.title, "Daily Mix 1");
        assert_eq!(tiles[0].title, "Daily Mix 1");
        assert_eq!(tiles[0].badge.as_deref(), Some("01 · Daily Mix"));
        assert_eq!(tiles[0].subtitle, first.subtitle);
        assert_eq!(tiles[0].cover_url, first.covers.first().cloned());
        assert!(tiles.iter().all(|tile| tile.badge.is_some() && tile.cover_url.is_some()));
        let keys: std::collections::HashSet<&str> = tiles.iter().map(|tile| tile.key.as_str()).collect();
        assert_eq!(keys.len(), tiles.len());
        let kinds: Vec<&str> = tiles.iter().filter_map(|tile| tile.badge.as_deref()).collect();
        assert!(kinds.iter().any(|kicker| kicker.ends_with("Scoperta")), "{kinds:?}");
        for (tile, mix) in tiles.iter().zip(snapshot.mixes.iter()) {
            // A tap opens the page and plays nothing: Riproduci is on the page.
            match model.activate(
                1,
                at,
                tiles.iter().position(|t| t.key == tile.key).unwrap_or(99),
                &PlaybackView::default(),
            ) {
                Some(HomeTap::Open(route)) => assert_eq!(route, Route::mix(&mix.id)),
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn the_mixes_follow_the_hero_shelf_and_lead_the_others() {
        let mut core = loaded();
        for n in 1..=4 {
            core.send(Command::library(LibraryCmd::RememberListen(track(n))));
        }
        let (home, _) = build(&core);
        let kinds: Vec<ShelfKind> = home.shelves.iter().map(|shelf| shelf.kind).collect();
        assert_eq!(
            kinds,
            [
                ShelfKind::Releases,
                ShelfKind::Mixes,
                ShelfKind::Listened,
                ShelfKind::Albums,
                ShelfKind::Alphabetical
            ]
        );
    }

    #[test]
    fn with_nothing_to_make_a_mix_from_there_is_no_shelf() {
        let (home, _) = build(&LocalCore::new(Config::default(), 1));
        assert!(home.shelves.is_empty());
    }
}
