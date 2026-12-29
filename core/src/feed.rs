//! The «uscite» (releases): the catalog's recent tracks grouped as the listener sees them (an album, or a
//! single), merged with the backend's own list of new releases (`GET /v1/releases/new`, [`NewReleases`])
//! when the backend has it. A track's `created_at` is when it entered the catalogue: it orders «Aggiunti di
//! recente» but never says a release is new. That is decided by [`crate::novelty`] from the original
//! release date (`Track::released_on`, `Track::original_released_on`, and the list's own dates).
//!
//! The list is a second source, not an authority: each of its items passes the same gate again, and one
//! that fails it (an old classic, a reissue) is left out. An item that is also among the recent tracks
//! becomes one release with them (same album, or same artist and title). Without the list (an older
//! server, an error) the feed is the recent tracks alone, as before.
//!
//! Among the releases that pass that gate, [`rank`] puts first what the listener most likely wants: the
//! artists they follow, then the artists they play (recent plays weigh more), then the artists heard next to
//! theirs (featured on what they play); only then, for artists the listener does not know, the freshest
//! week and what the server says is popular. One artist never fills the first shelf ([`ARTIST_SPREAD`]), and
//! the Home's lead turns each day among the top ones ([`lead`]). When nothing passes the gate the Home's
//! feature ([`Feed::feature`]) is the best other release for the listener, shown without «Nuova uscita».

use std::cmp::{Ordering, Reverse};
use std::collections::HashSet;

use uuid::Uuid;

use crate::api::models::ArtistRef;
use crate::api::{AlbumSummary, NewRelease, NewReleases, Official, RecordType, SourcePlaylist, Track};
use crate::config::taste::{self, ArtistTaste, Mix};
use crate::config::{FollowedArtist, PlayStat};
use crate::novelty::{self, Assessment, Facts, ReleaseDate};

/// Releases in the carousel at the top of the Home.
pub const HERO_COUNT: usize = 5;
/// Mixes shown on the Home.
const MIX_COUNT: usize = 4;
/// Artists in the row «I tuoi artisti».
const ARTIST_COUNT: usize = 20;

/// The Home feed, computed when the data changes and not on every frame: the library domain
/// rebuilds it when the recent tracks, the followed artists or the plays change.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Feed {
    /// All known releases: the really new ones first, in the order of [`rank`], then by the day they entered
    /// the catalogue.
    pub releases: Vec<Release>,
    /// What the Home shows large: today's lead among the first new releases ([`lead`]), or, when none is new, the release the listener
    /// most likely wants (followed or most played artist, popular, recently added). Only a new one may be
    /// labelled «Nuova uscita» ([`Release::is_new`]).
    pub feature: Option<Release>,
    /// The most recent ones with a cover to show large: the carousel.
    pub hero: Vec<Release>,
    /// The releases of the followed artists.
    pub news: Vec<Release>,
    pub mixes: Vec<Mix>,
    /// The artists to show in a circle, and whether they are "yours" (followed or listened to).
    pub artists: Vec<ArtistCard>,
    pub artists_are_yours: bool,
    /// The most played by the listener, from the first.
    pub top: Vec<PlayStat>,
}

impl Feed {
    /// Builds the feed from the catalog's recent tracks, the followed artists and the plays.
    /// `seed` keeps the mixes fixed for the whole session.
    pub fn build(tracks: &[Track], followed: &[FollowedArtist], stats: &[PlayStat], seed: u64) -> Self {
        Self::build_on(ReleaseDate::today(), tracks, followed, stats, seed)
    }

    /// [`Feed::build`] as of `today`: which releases are new depends on the day.
    pub fn build_on(
        today: ReleaseDate,
        tracks: &[Track],
        followed: &[FollowedArtist],
        stats: &[PlayStat],
        seed: u64,
    ) -> Self {
        Self::merged_on(today, tracks, None, followed, stats, seed)
    }

    /// [`Feed::build`] with the backend's new releases merged in (`None`: the recent tracks alone).
    pub fn merged(
        tracks: &[Track],
        listed: Option<&NewReleases>,
        followed: &[FollowedArtist],
        stats: &[PlayStat],
        seed: u64,
    ) -> Self {
        Self::merged_on(ReleaseDate::today(), tracks, listed, followed, stats, seed)
    }

    /// [`Feed::merged`] excluding any track in `excluded` from taste ranking, mixes, top tracks, and
    /// play-derived artist cards.
    pub fn merged_excluding(
        tracks: &[Track],
        listed: Option<&NewReleases>,
        followed: &[FollowedArtist],
        stats: &[PlayStat],
        excluded: &HashSet<Uuid>,
        seed: u64,
    ) -> Self {
        Self::merged_on_excluding(ReleaseDate::today(), tracks, listed, followed, stats, excluded, seed)
    }

    /// [`Feed::merged`] as of `today`.
    pub fn merged_on(
        today: ReleaseDate,
        tracks: &[Track],
        listed: Option<&NewReleases>,
        followed: &[FollowedArtist],
        stats: &[PlayStat],
        seed: u64,
    ) -> Self {
        Self::merged_on_excluding(today, tracks, listed, followed, stats, &HashSet::new(), seed)
    }

    /// [`Feed::merged_on`] with explicit taste exclusions.
    pub fn merged_on_excluding(
        today: ReleaseDate,
        tracks: &[Track],
        listed: Option<&NewReleases>,
        followed: &[FollowedArtist],
        stats: &[PlayStat],
        excluded: &HashSet<Uuid>,
        seed: u64,
    ) -> Self {
        let active_stats = taste::filter_stats(stats, excluded);
        let listed = listed.map_or(&[][..], |list| list.items.as_slice());
        let mut releases = merge(tracks, listed, today);
        let taste = Taste::on(today, followed, &active_stats);
        rank(&mut releases, &taste);
        let feature = feature(&releases, &taste).cloned();
        // The carousel opens on today's lead when it has a cover, then the others in order.
        let lead = feature.as_ref().filter(|f| f.is_new() && f.cover_url.is_some());
        let mut hero: Vec<Release> = lead
            .into_iter()
            .chain(releases.iter().filter(|r| r.cover_url.is_some() && Some(r.id) != lead.map(|f| f.id)))
            .cloned()
            .collect();
        hero.truncate(HERO_COUNT);
        let news: Vec<Release> = from_followed(&releases, followed).into_iter().cloned().collect();

        let mut cards: Vec<ArtistCard> = followed
            .iter()
            .map(|a| ArtistCard {
                artist: ArtistRef::new(a.id, a.name.clone()),
                cover_url: a.cover_url.clone(),
                tracks: 0,
            })
            .collect();
        for ArtistTaste { artist, cover_url, .. } in taste::top_artists(&active_stats) {
            if !cards.iter().any(|a| a.artist.id == artist.id) {
                cards.push(ArtistCard { artist, cover_url, tracks: 0 });
            }
        }
        let artists_are_yours = !cards.is_empty();
        for card in artists(tracks) {
            if !cards.iter().any(|a| a.artist.id == card.artist.id) {
                cards.push(card);
            }
        }
        cards.truncate(ARTIST_COUNT);

        Self {
            mixes: taste::mixes_excluding(&active_stats, tracks, MIX_COUNT, seed, excluded),
            top: taste::top_tracks(&active_stats, 10).into_iter().cloned().collect(),
            releases,
            feature,
            hero,
            news,
            artists: cards,
            artists_are_yours,
        }
    }
}

/// An album or a single, with the tracks the feed knows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The album's identifier, or the track's if it is a single without an album. A release known only from
    /// the backend's list with an official id has a synthetic one ([`crate::api::ListedId::uuid`]): it names
    /// the release, it opens nothing ([`Release::opens`] says what does).
    pub id: Uuid,
    /// `id` is a catalogue album: the release opens on its page and plays with `PlayAlbum`.
    pub is_album: bool,
    /// Album, single or EP, for the label: the list's `record_type` when it has the release.
    pub kind: RecordType,
    pub title: String,
    /// The artist, with their fans when the backend sends them.
    pub artist: ArtistRef,
    pub cover_url: Option<String>,
    /// The most recent day a track entered the catalogue. It orders the feed; it is not a release date. A
    /// release known only from the list has no track: its original release date stands in.
    pub created_at: String,
    /// The tracks among the recent ones; empty for a release known only from the list.
    pub tracks: Vec<Track>,
    /// What `GET /v1/releases/new` said of the release, when it is in that list.
    pub listed: Option<NewRelease>,
    /// Whether the release is really new, and its original release date, as of the day the feed was built.
    pub assessment: Assessment,
}

impl Release {
    /// Really new: an original release date within the window, and not a reissue.
    pub fn is_new(&self) -> bool {
        self.assessment.is_new()
    }

    /// The original release date to show next to «Nuova uscita», only if the release is new.
    pub fn new_on(&self) -> Option<ReleaseDate> {
        self.assessment.new_on()
    }

    /// The original release date, if the backend gave a valid one (new or not).
    pub fn released(&self) -> Option<ReleaseDate> {
        self.assessment.date
    }

    /// New, and arrived after the last visit to «Novità» (`seen`, a `created_at`).
    pub fn is_unseen(&self, seen: &str) -> bool {
        self.is_new() && self.created_at.as_str() > seen
    }

    /// How popular the server says the release is: the highest [`Track::popularity`] of its tracks, else the
    /// list's own value. `None` when the server sent none.
    pub fn popularity(&self) -> Option<u64> {
        self.tracks
            .iter()
            .filter_map(|t| t.popularity)
            .max()
            .or_else(|| self.listed.as_ref().and_then(|item| item.popularity))
    }

    /// How many fans the artist has, when the server says (the list's artist, or a track's).
    pub fn fans(&self) -> Option<u64> {
        self.artist.fans.or_else(|| self.tracks.iter().filter_map(|t| t.artist.fans).max())
    }

    /// How many tracks the release has, as far as known: the list's count, or the tracks among the recent
    /// ones. `None` when nothing says.
    pub fn track_count(&self) -> Option<usize> {
        let listed = self.listed.as_ref().and_then(|item| item.track_count).map(|n| n as usize);
        listed.into_iter().chain([self.tracks.len()]).max().filter(|count| *count > 0)
    }

    /// «Album», «Singolo» or «EP», for the text under the title.
    pub fn kind_label(&self) -> &'static str {
        self.kind.label()
    }

    /// The release's own fans, when the list says (`fans` of the item).
    pub fn album_fans(&self) -> Option<u64> {
        self.listed.as_ref().and_then(|item| item.fans)
    }

    /// The server says the artist is one of those the client follows (`followed` of the list).
    pub fn followed_by_server(&self) -> bool {
        self.listed.as_ref().is_some_and(|item| item.followed)
    }

    /// Where the release opens and plays: a catalogue album, the single track among the recent ones, or the
    /// official album of the list (the search's official album sheet, played through the resolve flow).
    pub fn opens(&self) -> Option<Opens<'_>> {
        if self.is_album {
            return Some(Opens::Album(self.id));
        }
        if let Some(track) = self.tracks.first() {
            return Some(Opens::Track(track));
        }
        self.listed.as_ref().and_then(NewRelease::official_album).map(Opens::Official)
    }

    /// The official catalogue's id of the artist, for a release known only from the list whose artist is not a
    /// catalogue artist: its page opens through `OpenMetaArtist`. `None` otherwise (`artist.id` opens it).
    pub fn official_artist(&self) -> Option<u64> {
        let listed = self.listed.as_ref().filter(|_| self.tracks.is_empty())?;
        listed.artist.id.and_then(|id| id.official())
    }
}

/// Where a release opens and plays ([`Release::opens`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opens<'a> {
    /// A catalogue album: its album page, and `PlayAlbum`.
    Album(Uuid),
    /// A single among the recent tracks: it plays.
    Track(&'a Track),
    /// An official album of the list: its sheet (`ExternalCmd::OpenPlaylist`), and
    /// `ExternalCmd::PlayRelease` to play it.
    Official(SourcePlaylist),
}

/// The releases of the given tracks as of `today`: the new ones first, then from the most recently added.
/// The tracks of one album become a single release; the order is that of `created_at` (ISO 8601 text,
/// which sorts like time).
pub fn releases(tracks: &[Track], today: ReleaseDate) -> Vec<Release> {
    merge(tracks, &[], today)
}

/// [`releases`] with the backend's list of new releases merged in. An item of the list joins the release of
/// the recent tracks with its catalogue album id, or with its artist's name and its title (the production
/// list carries the official catalogue's ids, which never equal a catalogue one): the release keeps its own
/// id, which plays its tracks. Otherwise it is a release of its own, kept only if it passes the novelty gate
/// (the second check: the list is never trusted alone). The list's dates join the tracks' in the assessment,
/// so a disagreement makes the release ambiguous, never new.
pub fn merge(tracks: &[Track], listed: &[NewRelease], today: ReleaseDate) -> Vec<Release> {
    let mut found: Vec<Release> = Vec::new();
    for track in tracks {
        let (id, is_album, title) = match &track.album {
            Some(album) => (album.id, true, album.title.clone()),
            None => (track.id, false, track.title.clone()),
        };
        match found.iter_mut().find(|r| r.id == id) {
            Some(release) => {
                if track.created_at > release.created_at {
                    release.created_at.clone_from(&track.created_at);
                }
                if release.cover_url.is_none() {
                    release.cover_url.clone_from(&track.cover_url);
                }
                release.tracks.push(track.clone());
            }
            None => found.push(Release {
                id,
                is_album,
                kind: if is_album { RecordType::Album } else { RecordType::Single },
                title,
                artist: track.artist.clone(),
                cover_url: track.cover_url.clone(),
                created_at: track.created_at.clone(),
                tracks: vec![track.clone()],
                listed: None,
                assessment: Assessment::UNKNOWN,
            }),
        }
    }
    let from_tracks = found.len();
    for item in listed {
        let id = item.id.uuid(Official::Album);
        let artist = item.artist.reference();
        let known = found.iter().position(|r| r.is_album && r.id == id).or_else(|| {
            let (title, name) = (compact(&item.title), compact(&item.artist.name));
            found.iter().position(|r| {
                (r.artist.id == artist.id || compact(&r.artist.name) == name) && compact(&r.title) == title
            })
        });
        match known {
            Some(at) if at < from_tracks => {
                let release = &mut found[at];
                if release.listed.is_none() {
                    release.kind = item.record_type;
                    if release.cover_url.is_none() {
                        release.cover_url.clone_from(&item.cover_url);
                    }
                    if release.artist.fans.is_none() {
                        release.artist.fans = item.artist.fans;
                    }
                    release.listed = Some(item.clone());
                }
            }
            // The list names the same release twice (another id, same artist and title): the first stays.
            Some(_) => {}
            None => found.push(Release {
                id,
                is_album: item.id.official().is_none(),
                kind: item.record_type,
                title: item.title.clone(),
                artist,
                cover_url: item.cover_url.clone(),
                created_at: String::new(),
                tracks: Vec::new(),
                listed: Some(item.clone()),
                assessment: Assessment::UNKNOWN,
            }),
        }
    }
    for release in &mut found {
        release.tracks.sort_by_key(|t| (t.track_no.unwrap_or(u32::MAX), t.created_at.clone()));
        release.assessment = assess(release, today);
    }
    // The list's own releases: only those the gate calls new, dated by their original release day.
    let mut index = 0;
    found.retain_mut(|release| {
        let own = index >= from_tracks;
        index += 1;
        if !own {
            return true;
        }
        match release.new_on() {
            Some(date) => {
                release.created_at = date.iso();
                true
            }
            None => false,
        }
    });
    found.sort_by(|a, b| {
        b.is_new()
            .cmp(&a.is_new())
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.title.cmp(&b.title))
    });
    found
}

/// The name to recognise an artist by, only for an artist of the official catalogue (a synthetic id): a
/// catalogue artist is recognised by id alone, so a namesake never passes for them.
fn by_name(artist: &ArtistRef) -> Option<String> {
    Some(compact(&artist.name)).filter(|name| Official::Artist.owns(artist.id) && !name.is_empty())
}

/// A title or a name without case, spaces or punctuation, to tell the same release under two ids.
fn compact(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whether `release` is new, from what its tracks and the list say about when the music came out.
fn assess(release: &Release, today: ReleaseDate) -> Assessment {
    let listed = release.listed.as_ref();
    let released: Vec<&str> = release
        .tracks
        .iter()
        .filter_map(|t| t.released_on.as_deref())
        .chain(listed.and_then(|item| item.released_on.as_deref()))
        .collect();
    let original: Vec<&str> = release
        .tracks
        .iter()
        .filter_map(|t| t.original_released_on.as_deref())
        .chain(listed.and_then(|item| item.original_released_on.as_deref()))
        .collect();
    let titles: Vec<&str> = release.tracks.iter().map(|t| t.title.as_str()).collect();
    // A single is its own track: its title is the release's, and the track title carries no extra mark.
    let track_titles: &[&str] = if release.is_album { &titles } else { &[] };
    let added = release.tracks.iter().map(|t| t.created_at.as_str()).find(|d| !d.is_empty());
    novelty::assess(
        &Facts {
            title: &release.title,
            track_titles,
            released_on: &released,
            original_on: &original,
            added_on: added,
        },
        today,
    )
}

/// A play this many days old weighs half a play of today (`weight = plays · D / (D + age)`): what the listener
/// plays now counts more than what they played last season.
const PLAY_DECAY_DAYS: u64 = 30;
/// Two releases of one artist stay at least this many places apart at the top of the new releases ([`rank`]):
/// one artist cannot fill the Home's first shelf, however many releases they put out.
pub const ARTIST_SPREAD: usize = 6;
/// The Home's lead rotates, one a day, among at most this many new releases of equal interest ([`lead`]).
pub const LEAD_ROTATION: usize = 3;
/// Played artists (not followed) sent in `artists=` at most, so the followed ones still fit.
const PLAYED_SENT: usize = 12;

/// What the listener's own data says about an artist: followed, how much played (local plays, the recent ones
/// weighing more), and the artists heard next to them (featured on the tracks they play). An artist is known
/// by catalogue id; the artist of a release known only from the backend's list carries the official
/// catalogue's id (a synthetic UUID), which no local follow or play has, so that one is recognised by name.
#[derive(Debug, Default, Clone)]
pub struct Taste {
    followed: Vec<(Uuid, String)>,
    /// Artist, compact name, decayed weight in thousandths of a play.
    plays: Vec<(Uuid, String, u64)>,
    /// Compact names of the artists featured on the played tracks, with half the weight of those plays.
    near: Vec<(String, u64)>,
    /// The day (since 1970) the feed is built: it turns the lead ([`lead`]).
    day: i64,
}

/// How much a release interests the listener ([`Taste::interest`]): compared field by field, the highest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Interest {
    /// 3 followed, 2 played (or asked for in `artists=`, which the server echoes as `followed`), 1 heard next
    /// to what the listener plays (featured with them), 0 a stranger.
    tier: u8,
    /// Within the tier: the decayed plays (or the weight of the link, for tier 1).
    affinity: u64,
}

impl Taste {
    /// From the followed artists and the local play counts, as of today.
    pub fn of(followed: &[FollowedArtist], stats: &[PlayStat]) -> Self {
        Self::on(ReleaseDate::today(), followed, stats)
    }

    /// [`Taste::of`] as of `today`: the plays decay from that day, and the lead turns with it. Pure.
    pub fn on(today: ReleaseDate, followed: &[FollowedArtist], stats: &[PlayStat]) -> Self {
        let day = today.to_days();
        let now = u64::try_from(day).unwrap_or(0).saturating_mul(86_400);
        let mut plays: Vec<(Uuid, String, u64)> = Vec::new();
        let mut near: Vec<(String, u64)> = Vec::new();
        for stat in stats {
            let weight = decayed(stat.plays, stat.last_played, now);
            let artist = &stat.track.artist;
            match plays.iter_mut().find(|(id, ..)| *id == artist.id) {
                Some((.., total)) => *total = total.saturating_add(weight),
                None => plays.push((artist.id, compact(&artist.name), weight)),
            }
            for name in featured(&stat.track.title) {
                match near.iter_mut().find(|(known, _)| *known == name) {
                    Some((_, total)) => *total = total.saturating_add(weight / 2),
                    None => near.push((name, weight / 2)),
                }
            }
        }
        plays.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        Self { followed: followed.iter().map(|f| (f.id, compact(&f.name))).collect(), plays, near, day }
    }

    fn follows(&self, artist: &ArtistRef) -> bool {
        let name = by_name(artist);
        self.followed.iter().any(|(id, known)| *id == artist.id || name.as_ref() == Some(known))
    }

    fn plays(&self, artist: &ArtistRef) -> u64 {
        let name = by_name(artist);
        let by_id = self.plays.iter().find(|(id, ..)| *id == artist.id);
        by_id
            .or_else(|| self.plays.iter().find(|(_, known, _)| name.as_ref() == Some(known)))
            .map_or(0, |(.., plays)| *plays)
    }

    /// How close `release` is to what the listener hears without being one of their artists: its artist is
    /// featured on the tracks they play, or it features one of their artists (in its title or its tracks'). A
    /// name match on purpose: a featured artist has no id, and a namesake only lifts a release a little.
    fn near(&self, release: &Release) -> u64 {
        let artist = compact(&release.artist.name);
        let heard = self.near.iter().filter(|(name, _)| *name == artist).map(|(_, w)| *w).sum::<u64>();
        let titles =
            std::iter::once(release.title.as_str()).chain(release.tracks.iter().map(|t| t.title.as_str()));
        let mut guests: Vec<String> = titles.flat_map(featured).collect();
        guests.sort();
        guests.dedup();
        let with_theirs = guests
            .iter()
            .map(|guest| {
                let played = self.plays.iter().find(|(_, name, _)| name == guest).map_or(0, |(.., w)| *w);
                let followed = self.followed.iter().any(|(_, name)| name == guest);
                played / 2 + if followed { 1_000 } else { 0 }
            })
            .sum::<u64>();
        heard.saturating_add(with_theirs)
    }

    /// The listener's interest in `release`: the tier of its artist, then the affinity within it.
    fn interest(&self, release: &Release) -> Interest {
        let artist = &release.artist;
        let plays = self.plays(artist);
        if self.follows(artist) {
            return Interest { tier: 3, affinity: plays };
        }
        if plays > 0 || release.followed_by_server() {
            return Interest { tier: 2, affinity: plays };
        }
        match self.near(release) {
            0 => Interest { tier: 0, affinity: 0 },
            near => Interest { tier: 1, affinity: near },
        }
    }
}

/// `plays` played last at `last_played` (seconds since 1970; 0 unknown, not decayed), as of `now`, in
/// thousandths of a play.
fn decayed(plays: u32, last_played: u64, now: u64) -> u64 {
    let age = if last_played == 0 { 0 } else { now.saturating_sub(last_played) / 86_400 };
    u64::from(plays) * 1_000 * PLAY_DECAY_DAYS / (PLAY_DECAY_DAYS + age)
}

/// The artists a title features, as compact names: «BEBE (feat. Baby Gang)», «Calle (ft. Capo Plaza & Sacky)»,
/// «Song (with A, B)». Empty when it features nobody.
pub fn featured(title: &str) -> Vec<String> {
    const MARKERS: [&str; 6] = ["featuring ", "feat. ", "feat ", "ft. ", "ft ", "with "];
    let lower = title.to_lowercase();
    let Some(start) = MARKERS
        .iter()
        .filter_map(|marker| {
            lower.match_indices(marker).find_map(|(at, _)| {
                let before = lower[..at].chars().next_back();
                let boundary = matches!(before, Some('(' | '[' | ' ' | '-'));
                // «with» only inside brackets: «Dance with me» features nobody.
                let bracketed = *marker != "with " || matches!(before, Some('(' | '['));
                (boundary && bracketed).then_some(at + marker.len())
            })
        })
        .min()
    else {
        return Vec::new();
    };
    let rest = &lower[start..];
    let rest = rest.split([')', ']']).next().unwrap_or_default();
    let rest = rest.split(" - ").next().unwrap_or_default();
    let mut names: Vec<String> = rest
        .split([',', '&', '/', '+'])
        .flat_map(|part| part.split(" x ").flat_map(|p| p.split(" e ")).flat_map(|p| p.split(" and ")))
        .map(compact)
        .filter(|name| !name.is_empty())
        .collect();
    names.dedup();
    names
}

/// Orders the releases for the Home and its shelves. Pure. The gate comes first and is never crossed: every
/// new release ([`Release::is_new`]) before every other. Among the new ones, the listener's taste
/// ([`Taste::interest`]): the artists they follow, then the ones they play (recent plays weigh more), then the
/// artists heard next to theirs; within a tier, the closest first. Strangers come by the freshest week, then
/// by how popular (the order of magnitude of the artist's fans), then the newest date, then the exact fans
/// and popularity: a huge artist the listener never plays does not pass one they do. Then the new ones are
/// spread ([`ARTIST_SPREAD`]) so one artist never fills the first shelf. The others keep the catalogue's
/// order: the most recently added first.
pub fn rank(releases: &mut [Release], taste: &Taste) {
    let today = taste.day;
    releases.sort_by(|a, b| {
        b.is_new().cmp(&a.is_new()).then_with(|| {
            let interest = if a.is_new() {
                let key = |r: &Release| {
                    let day = r.released().map(|date| date.to_days());
                    let week = day.map_or(i64::MAX, |day| (today - day).max(0) / 7);
                    let magnitude = r.fans().map_or(0, |fans| fans.checked_ilog10().map_or(0, |m| m + 1));
                    (
                        taste.interest(r),
                        Reverse(week),
                        magnitude,
                        day,
                        r.fans().unwrap_or(0),
                        r.popularity().unwrap_or(0),
                        r.album_fans().unwrap_or(0),
                    )
                };
                key(b).cmp(&key(a))
            } else {
                Ordering::Equal
            };
            interest.then_with(|| b.created_at.cmp(&a.created_at)).then_with(|| a.title.cmp(&b.title))
        })
    });
    let new = releases.iter().take_while(|r| r.is_new()).count();
    spread(&mut releases[..new]);
}

/// Keeps two releases of one artist [`ARTIST_SPREAD`] places apart where the others allow it: each place takes
/// the best remaining release whose artist was not among the last ones placed. Stable otherwise.
fn spread(releases: &mut [Release]) {
    let mut rest: Vec<(String, Release)> =
        releases.iter().map(|r| (compact(&r.artist.name), r.clone())).collect();
    let mut placed: Vec<String> = Vec::with_capacity(rest.len());
    for slot in releases.iter_mut() {
        let recent = &placed[placed.len().saturating_sub(ARTIST_SPREAD - 1)..];
        let at = rest.iter().position(|(artist, _)| !recent.contains(artist)).unwrap_or(0);
        let (artist, release) = rest.remove(at);
        placed.push(artist);
        *slot = release;
    }
}

/// Which of the ranked `releases` leads the Home today: among the first new ones of the top tier (at most
/// [`LEAD_ROTATION`]), one a day, so the lead is not the same release for weeks. `0` when the first is not new.
/// Pure: the same day gives the same lead.
pub fn lead(releases: &[Release], taste: &Taste) -> usize {
    let Some(first) = releases.first().filter(|r| r.is_new()) else { return 0 };
    let tier = taste.interest(first).tier;
    let candidates = releases
        .iter()
        .take(LEAD_ROTATION)
        .take_while(|r| r.is_new() && taste.interest(r).tier == tier)
        .count()
        .max(1);
    usize::try_from(taste.day.rem_euclid(candidates as i64)).unwrap_or(0)
}

/// The Home's feature among ranked `releases`: the lead ([`lead`]) if it is new; otherwise the release of most
/// interest to the listener (followed, played, near them, then popular), the most recently added on a tie. Pure.
pub fn feature<'a>(releases: &'a [Release], taste: &Taste) -> Option<&'a Release> {
    match releases.first() {
        Some(first) if first.is_new() => releases.get(lead(releases, taste)),
        _ => releases
            .iter()
            .enumerate()
            .min_by_key(|(position, release)| {
                let fans = (release.fans().unwrap_or(0), release.popularity().unwrap_or(0));
                (Reverse((taste.interest(release), fans, release.album_fans().unwrap_or(0))), *position)
            })
            .map(|(_, release)| release),
    }
}

/// The artists to send to `GET /v1/releases/new`, as ids in text, the most relevant first, so the server's
/// list is the listener's and not only the service's most popular: the followed artists they play (most played
/// first), then up to [`PLAYED_SENT`] artists they play without following, then the other followed ones (the
/// most recently followed first), then the rest of the played ones. Each is sent by its catalogue UUID and,
/// right after, by the official catalogue's id when the core knows it (`official`: from the artist sheets
/// opened in this session), since the server matches those. At most [`crate::api::releases::MAX_ARTISTS`]
/// ids. Pure.
pub fn release_artists(
    followed: &[FollowedArtist],
    stats: &[PlayStat],
    official: impl Fn(Uuid) -> Option<u64>,
) -> Vec<String> {
    release_artists_excluding(followed, stats, &HashSet::new(), official)
}

/// Like [`release_artists`], ignoring play stats of excluded tracks.
pub fn release_artists_excluding(
    followed: &[FollowedArtist],
    stats: &[PlayStat],
    excluded: &HashSet<Uuid>,
    official: impl Fn(Uuid) -> Option<u64>,
) -> Vec<String> {
    let plays = taste::top_artists_excluding(stats, excluded);
    let played = |id: Uuid| plays.iter().find(|a| a.artist.id == id).map_or(0, |a| a.plays);
    let mut ranked: Vec<(u32, Uuid)> = followed.iter().map(|artist| (played(artist.id), artist.id)).collect();
    // A stable sort: equal plays keep the followed list's order.
    ranked.sort_by_key(|(plays, _)| Reverse(*plays));
    let (followed_played, followed_rest): (Vec<Uuid>, Vec<Uuid>) = {
        let split = ranked.iter().take_while(|(plays, _)| *plays > 0).count();
        (
            ranked[..split].iter().map(|(_, id)| *id).collect(),
            ranked[split..].iter().map(|(_, id)| *id).collect(),
        )
    };
    let unfollowed: Vec<Uuid> = plays
        .iter()
        .filter(|a| a.plays > 0 && !followed.iter().any(|f| f.id == a.artist.id))
        .map(|a| a.artist.id)
        .collect();
    let (first_played, more_played) = unfollowed.split_at(unfollowed.len().min(PLAYED_SENT));
    let order = followed_played.iter().chain(first_played).chain(&followed_rest).chain(more_played);
    let mut ids: Vec<String> = Vec::new();
    for id in order {
        for text in std::iter::once(id.to_string()).chain(official(*id).map(|number| number.to_string())) {
            if !ids.contains(&text) {
                ids.push(text);
            }
        }
    }
    ids.truncate(crate::api::releases::MAX_ARTISTS);
    ids
}

/// The releases of the followed artists, from the most recent.
pub fn from_followed<'a>(releases: &'a [Release], followed: &[FollowedArtist]) -> Vec<&'a Release> {
    releases
        .iter()
        .filter(|r| {
            let name = by_name(&r.artist);
            r.followed_by_server()
                || followed
                    .iter()
                    .any(|f| f.id == r.artist.id || name.as_deref() == Some(compact(&f.name).as_str()))
        })
        .collect()
}

/// How many new releases arrived since the last time "Novità" was looked at.
pub fn unread(news: &[&Release], seen: &str) -> usize {
    news.iter().filter(|r| r.is_unseen(seen)).count()
}

/// An ISO 8601 date (`2026-05-01T10:00:00Z`) in short words: "1 mag 2026".
pub fn date_label(iso: &str) -> Option<String> {
    const MONTHS: [&str; 12] =
        ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];
    let year = iso.get(0..4)?;
    let month: usize = iso.get(5..7)?.parse().ok()?;
    let day: u32 = iso.get(8..10)?.parse().ok()?;
    let name = MONTHS.get(month.checked_sub(1)?)?;
    Some(format!("{day} {name} {year}"))
}

/// An artist to show in a circle: who they are, with their image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistCard {
    pub artist: ArtistRef,
    pub cover_url: Option<String>,
    /// Tracks of this artist in the feed: used to order who has the most material.
    pub tracks: usize,
}

/// The artists present in the given tracks: the best known first, then those with the most tracks (the catalogue's recent
/// tracks are what its users brought in last, and how many each has says who they listen to, not whom to start from). An
/// artist's image is the cover of one of their tracks.
pub fn artists(tracks: &[Track]) -> Vec<ArtistCard> {
    let mut found: Vec<ArtistCard> = Vec::new();
    for track in tracks {
        match found.iter_mut().find(|a| a.artist.id == track.artist.id) {
            Some(known) => {
                known.tracks += 1;
                if known.cover_url.is_none() {
                    known.cover_url.clone_from(&track.cover_url);
                }
            }
            None => found.push(ArtistCard {
                artist: track.artist.clone(),
                cover_url: track.cover_url.clone(),
                tracks: 1,
            }),
        }
    }
    let known = |card: &ArtistCard| card.artist.fans.unwrap_or(0);
    found.sort_by(|a, b| {
        (known(b), b.tracks).cmp(&(known(a), a.tracks)).then_with(|| a.artist.name.cmp(&b.artist.name))
    });
    found
}

/// An artist's tracks to put first: the most played by the listener, then the most recent.
pub fn popular(tracks: &[Track], stats: &[PlayStat], count: usize) -> Vec<Track> {
    popular_excluding(tracks, stats, &HashSet::new(), count)
}

/// Like [`popular`], ignoring play stats of excluded tracks and preferring non-excluded tracks first.
pub fn popular_excluding(
    tracks: &[Track],
    stats: &[PlayStat],
    excluded: &HashSet<Uuid>,
    count: usize,
) -> Vec<Track> {
    let plays = |t: &Track| {
        if excluded.contains(&t.id) {
            0
        } else {
            stats.iter().find(|s| s.track.id == t.id).map_or(0, |s| s.plays)
        }
    };
    let mut ranked: Vec<&Track> = tracks.iter().collect();
    ranked.sort_by(|a, b| {
        excluded
            .contains(&a.id)
            .cmp(&excluded.contains(&b.id))
            .then_with(|| plays(b).cmp(&plays(a)))
            .then_with(|| b.created_at.cmp(&a.created_at))
    });
    ranked.into_iter().take(count).cloned().collect()
}

/// The artists of the given albums and tracks, in the order they appear (the album covers
/// first: they are the most carefully made). An artist appears only once.
pub fn artists_from(albums: &[AlbumSummary], tracks: &[Track]) -> Vec<ArtistCard> {
    let mut found: Vec<ArtistCard> = Vec::new();
    let mut add = |artist: &ArtistRef, cover_url: Option<&String>| match found
        .iter_mut()
        .find(|a| a.artist.id == artist.id)
    {
        Some(known) => {
            known.tracks += 1;
            if known.cover_url.is_none() {
                known.cover_url = cover_url.cloned();
            }
        }
        None => found.push(ArtistCard { artist: artist.clone(), cover_url: cover_url.cloned(), tracks: 1 }),
    };
    for album in albums {
        add(&album.artist, album.cover_url.as_ref());
    }
    for track in tracks {
        add(&track.artist, track.cover_url.as_ref());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::{AlbumRef, fixtures::track};
    use crate::api::{ListedArtist, ListedId};

    fn today() -> ReleaseDate {
        ReleaseDate::ymd(2026, 12, 10).unwrap()
    }

    /// A track of the album `album`, added on `created`, released on `released` (`None`: unknown).
    fn released(n: u128, album: u128, title: &str, created: &str, released: Option<&str>) -> Track {
        let mut t = on_album(n, album, created);
        t.album = Some(AlbumRef { id: Uuid::from_u128(album), title: title.into() });
        t.released_on = released.map(str::to_owned);
        t
    }

    fn on_album(n: u128, album: u128, created: &str) -> Track {
        let mut t = track(n);
        t.album = Some(AlbumRef { id: Uuid::from_u128(album), title: format!("Album {album}") });
        t.track_no = Some(n as u32);
        t.created_at = created.into();
        t
    }

    fn single(n: u128, created: &str) -> Track {
        let mut t = track(n);
        t.album = None;
        t.created_at = created.into();
        t
    }

    #[test]
    fn the_tracks_of_an_album_become_one_release() {
        let tracks = [on_album(1, 10, "2026-03-01"), on_album(2, 10, "2026-03-02"), single(3, "2026-01-01")];
        let found = releases(&tracks, today());
        assert_eq!(found.len(), 2);
        assert!(found[0].is_album && found[0].tracks.len() == 2);
        assert_eq!(found[0].created_at, "2026-03-02");
        assert!(!found[1].is_album);
    }

    #[test]
    fn the_newest_release_comes_first() {
        let tracks = [single(1, "2026-01-01"), single(2, "2026-05-01"), single(3, "2026-03-01")];
        let order: Vec<Uuid> = releases(&tracks, today()).iter().map(|r| r.id).collect();
        assert_eq!(order, [track(2).id, track(3).id, track(1).id]);
    }

    #[test]
    fn tracks_of_an_album_are_in_album_order() {
        let tracks =
            [on_album(3, 10, "2026-03-01"), on_album(1, 10, "2026-03-01"), on_album(2, 10, "2026-03-01")];
        let numbers: Vec<_> = releases(&tracks, today())[0].tracks.iter().map(|t| t.track_no).collect();
        assert_eq!(numbers, [Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn only_followed_artists_make_the_news() {
        let mut other = single(2, "2026-02-01");
        other.artist = ArtistRef::new(Uuid::from_u128(900), "Sale");
        let tracks = [single(1, "2026-01-01"), other];
        let all = releases(&tracks, today());
        let followed = [FollowedArtist { id: tracks[1].artist.id, name: "Sale".into(), cover_url: None }];
        let news = from_followed(&all, &followed);
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].artist.name, "Sale");
    }

    #[test]
    fn unread_counts_what_came_after_the_last_visit() {
        let mut tracks = [single(1, "2026-11-01"), single(2, "2026-11-20"), single(3, "2026-12-05")];
        for (track, released) in tracks.iter_mut().zip(["2026-10-20", "2026-11-18", "2026-12-04"]) {
            track.released_on = Some(released.into());
        }
        let all = releases(&tracks, today());
        let news: Vec<&Release> = all.iter().collect();
        assert_eq!(unread(&news, ""), 3);
        assert_eq!(unread(&news, "2026-11-20"), 1);
        assert_eq!(unread(&news, "2026-12-06"), 0);
    }

    #[test]
    fn albums_and_tracks_give_each_artist_once() {
        let mut a = single(1, "2026-01-01");
        let mut b = single(2, "2026-01-01");
        a.artist = ArtistRef::new(Uuid::from_u128(1), "Uno");
        b.artist = ArtistRef::new(Uuid::from_u128(2), "Due");
        let album = AlbumSummary {
            id: Uuid::from_u128(9),
            title: "Banchi".into(),
            released_on: None,
            artist: a.artist.clone(),
            track_count: 3,
            cover_url: Some("https://archive.org/img/9".into()),
        };
        let found = artists_from(&[album], &[a, b]);
        let names: Vec<_> = found.iter().map(|c| c.artist.name.as_str()).collect();
        assert_eq!(names, ["Uno", "Due"]);
        assert_eq!(found[0].cover_url.as_deref(), Some("https://archive.org/img/9"));
    }

    #[test]
    fn popular_tracks_are_the_most_played_then_the_newest() {
        let tracks = [single(1, "2026-01-01"), single(2, "2026-03-01"), single(3, "2026-02-01")];
        let stats = [PlayStat { track: tracks[0].clone(), plays: 4, last_played: 10 }];
        let order: Vec<Uuid> = popular(&tracks, &stats, 3).iter().map(|t| t.id).collect();
        assert_eq!(order, [track(1).id, track(2).id, track(3).id]);
        assert_eq!(popular(&tracks, &stats, 2).len(), 2);
    }

    fn dated(n: u128, created: &str, cover: bool) -> Track {
        let mut t = track(n);
        t.album = None;
        t.created_at = created.into();
        t.cover_url = cover.then(|| format!("https://archive.org/img/{n}"));
        t
    }

    #[test]
    fn the_hero_shows_the_newest_releases_that_have_a_cover() {
        let tracks: Vec<Track> = (1..=8).map(|n| dated(n, &format!("2026-0{n}-01"), n != 8)).collect();
        let feed = Feed::build(&tracks, &[], &[], 1);
        assert_eq!(feed.hero.len(), HERO_COUNT);
        assert!(feed.hero.iter().all(|r| r.cover_url.is_some()));
        assert_eq!(feed.hero[0].id, track(7).id);
    }

    #[test]
    fn the_news_are_the_releases_of_followed_artists() {
        let mut a = dated(1, "2026-01-01", true);
        let mut b = dated(2, "2026-02-01", true);
        a.artist = ArtistRef::new(Uuid::from_u128(11), "Uno");
        b.artist = ArtistRef::new(Uuid::from_u128(22), "Due");
        let followed = [FollowedArtist { id: b.artist.id, name: "Due".into(), cover_url: None }];
        let feed = Feed::build(&[a, b], &followed, &[], 1);
        assert_eq!(feed.news.len(), 1);
        assert_eq!(feed.news[0].artist.name, "Due");
    }

    #[test]
    fn followed_artists_come_first_in_the_artist_row() {
        let mut a = dated(1, "2026-01-01", true);
        let mut b = dated(2, "2026-02-01", true);
        a.artist = ArtistRef::new(Uuid::from_u128(11), "Uno");
        b.artist = ArtistRef::new(Uuid::from_u128(22), "Due");
        let followed = [FollowedArtist { id: a.artist.id, name: "Uno".into(), cover_url: None }];
        let feed = Feed::build(&[b, a], &followed, &[], 1);
        assert!(feed.artists_are_yours);
        assert_eq!(feed.artists[0].artist.name, "Uno");
        assert_eq!(feed.artists.len(), 2);
    }

    #[test]
    fn without_taste_the_artists_come_from_the_catalogue() {
        let feed = Feed::build(&[dated(1, "2026-01-01", true)], &[], &[], 1);
        assert!(!feed.artists_are_yours);
        assert_eq!(feed.artists.len(), 1);
    }

    #[test]
    fn dates_read_in_italian() {
        assert_eq!(date_label("2026-05-01T10:00:00Z").as_deref(), Some("1 mag 2026"));
        assert_eq!(date_label("2025-12-24").as_deref(), Some("24 dic 2025"));
    }

    #[test]
    fn a_broken_date_gives_nothing() {
        assert_eq!(date_label("ieri"), None);
        assert_eq!(date_label("2026-13-01"), None);
    }

    #[test]
    fn the_best_known_artists_come_first_then_those_with_more_tracks() {
        let mut a = single(1, "2026-01-01");
        let mut b = single(2, "2026-01-01");
        let mut c = single(3, "2026-01-01");
        a.artist = ArtistRef::new(Uuid::from_u128(1), "Uno");
        b.artist = ArtistRef::new(Uuid::from_u128(2), "Due");
        c.artist = b.artist.clone();
        let found = artists(&[a.clone(), b.clone(), c.clone()]);
        assert_eq!(found[0].artist.name, "Due");
        assert_eq!(found[0].tracks, 2);
        a.artist.fans = Some(20_232_765);
        assert_eq!(artists(&[b, c, a])[0].artist.name, "Uno");
    }

    #[test]
    fn an_old_album_added_today_is_not_new_and_does_not_lead() {
        let tracks = [
            // OK Computer, 1997, indexed yesterday: the most recently added, but not new.
            released(1, 10, "OK Computer", "2026-12-09T10:00:00Z", Some("1997-05-21")),
            released(2, 20, "Banchi di sabbia", "2026-11-02T10:00:00Z", Some("2026-11-27")),
        ];
        let found = releases(&tracks, today());
        assert_eq!(found[0].title, "Banchi di sabbia", "the new one leads even if added earlier");
        assert!(found[0].is_new());
        assert_eq!(found[0].new_on().unwrap().dotted(), "27.11.2026");
        assert!(!found[1].is_new() && found[1].new_on().is_none());
        assert_eq!(found[1].released().unwrap().year, 1997, "the original date is still known");
    }

    #[test]
    fn without_a_release_date_nothing_is_new_whatever_the_catalogue_says() {
        let tracks =
            [released(1, 10, "Senza data", "2026-12-09T10:00:00Z", None), single(2, "2026-12-09T10:00:00Z")];
        let feed = Feed::build_on(today(), &tracks, &[], &[], 1);
        assert!(feed.releases.iter().all(|r| !r.is_new() && r.released().is_none()));
    }

    #[test]
    fn a_remaster_of_an_old_album_is_a_reissue() {
        let mut tracks = [released(1, 10, "Rumours (Deluxe Edition)", "2026-12-09", Some("2026-12-01"))];
        assert!(!releases(&tracks, today())[0].is_new());
        tracks[0].original_released_on = Some("1977-02-04".into());
        let found = &releases(&tracks, today())[0];
        assert!(!found.is_new());
        assert_eq!(found.released().unwrap().year, 1977);
    }

    #[test]
    fn a_single_released_this_week_is_new() {
        let mut one = single(1, "2026-12-08");
        one.released_on = Some("2026-12-05".into());
        let found = releases(&[one], today());
        assert!(!found[0].is_album && found[0].is_new());
    }

    #[test]
    fn a_remastered_track_marks_its_album() {
        let mut a = released(1, 10, "Disco", "2026-12-09", Some("2026-12-01"));
        a.title = "Brano - 2011 Remaster".into();
        assert!(!releases(&[a], today())[0].is_new());
    }

    #[test]
    fn only_new_releases_count_as_unread() {
        let mut fresh = released(1, 10, "Nuovo", "2026-12-08", Some("2026-12-05"));
        fresh.artist = ArtistRef::new(Uuid::from_u128(11), "Uno");
        let mut old = released(2, 20, "Vecchio", "2026-12-09", Some("1997-05-21"));
        old.artist = fresh.artist.clone();
        let followed = [FollowedArtist { id: fresh.artist.id, name: "Uno".into(), cover_url: None }];
        let feed = Feed::build_on(today(), &[fresh, old], &followed, &[], 1);
        assert_eq!(feed.news.len(), 2, "both are by an artist you follow");
        let news: Vec<&Release> = feed.news.iter().collect();
        assert_eq!(unread(&news, ""), 1);
        assert_eq!(unread(&news, "2026-12-08"), 0);
    }

    #[test]
    fn the_hero_leads_with_the_new_releases() {
        let mut old = dated(1, "2026-12-09", true);
        old.released_on = Some("1991-09-24".into());
        let mut new = dated(2, "2026-11-01", true);
        new.released_on = Some("2026-12-02".into());
        let feed = Feed::build_on(today(), &[old, new], &[], &[], 1);
        assert_eq!(feed.hero[0].id, track(2).id);
        assert!(feed.hero[0].is_new() && !feed.hero[1].is_new());
    }

    /// A release of `album` by artist `artist`, added on `created`, released on `released`.
    fn by(n: u128, album: u128, artist: u128, created: &str, released: &str) -> Track {
        let mut t = self::released(n, album, &format!("Album {album}"), created, Some(released));
        t.artist = ArtistRef::new(Uuid::from_u128(artist), format!("Artista {artist}"));
        t
    }

    fn follow(artist: u128) -> FollowedArtist {
        FollowedArtist { id: Uuid::from_u128(artist), name: format!("Artista {artist}"), cover_url: None }
    }

    fn plays(n: u128, artist: u128, plays: u32) -> PlayStat {
        let mut t = track(n);
        t.artist = ArtistRef::new(Uuid::from_u128(artist), format!("Artista {artist}"));
        PlayStat { track: t, plays, last_played: 0 }
    }

    fn ids(feed: &Feed) -> Vec<u128> {
        feed.releases.iter().map(|r| r.id.as_u128()).collect()
    }

    #[test]
    fn a_followed_artists_new_release_wins_over_a_newer_one_and_an_old_classic_never_leads() {
        let tracks = [
            // An old classic indexed yesterday: the freshest catalogue date, but not new.
            by(1, 10, 100, "2026-12-09T10:00:00Z", "1997-05-21"),
            // A new release from an artist nobody follows, the newest of all.
            by(2, 20, 200, "2026-12-08T10:00:00Z", "2026-12-08"),
            // A new release from a followed artist, a little older.
            by(3, 30, 300, "2026-11-20T10:00:00Z", "2026-11-20"),
        ];
        let feed = Feed::build_on(today(), &tracks, &[follow(300)], &[], 1);
        assert_eq!(ids(&feed), [30, 20, 10]);
        let feature = feed.feature.as_ref().unwrap();
        assert_eq!(feature.id.as_u128(), 30);
        assert!(feature.is_new());
        assert_eq!(feed.news[0].id.as_u128(), 30);
    }

    #[test]
    fn among_new_releases_plays_then_the_freshest_week_then_popularity_decide() {
        let mut popular = by(1, 10, 100, "2026-12-01", "2026-11-01");
        popular.popularity = Some(9_000);
        let played = by(2, 20, 200, "2026-12-01", "2026-11-02");
        let newest = by(3, 30, 300, "2026-12-01", "2026-12-05");
        let older = by(4, 40, 400, "2026-12-09", "2026-11-25");
        let tracks = [popular, played, newest, older];
        let feed = Feed::build_on(today(), &tracks, &[], &[plays(9, 200, 12)], 1);
        assert_eq!(
            ids(&feed),
            [20, 30, 40, 10],
            "plays, then the freshest week: popularity alone does not lead"
        );
    }

    #[test]
    fn without_popularity_and_taste_the_newest_new_release_leads() {
        let tracks = [by(1, 10, 100, "2026-12-09", "2026-11-01"), by(2, 20, 200, "2026-11-01", "2026-12-01")];
        let feed = Feed::build_on(today(), &tracks, &[], &[], 1);
        assert_eq!(ids(&feed), [20, 10]);
    }

    #[test]
    fn when_nothing_is_new_the_feature_is_the_listeners_best_but_never_new() {
        let tracks = [
            by(1, 10, 100, "2026-12-09", "1997-05-21"),
            by(2, 20, 200, "2026-12-01", "1991-09-24"),
            by(3, 30, 300, "2026-11-01", "2001-01-01"),
        ];
        let feed = Feed::build_on(today(), &tracks, &[], &[], 1);
        assert_eq!(feed.feature.as_ref().unwrap().id.as_u128(), 10, "no taste: the most recently added");
        let feed = Feed::build_on(today(), &tracks, &[], &[plays(9, 300, 4)], 1);
        assert_eq!(feed.feature.as_ref().unwrap().id.as_u128(), 30, "the artist the listener plays");
        let feed = Feed::build_on(today(), &tracks, &[follow(200)], &[plays(9, 300, 4)], 1);
        let feature = feed.feature.as_ref().unwrap();
        assert_eq!(feature.id.as_u128(), 20, "a followed artist first");
        assert!(!feature.is_new() && feature.new_on().is_none());
        assert_eq!(ids(&feed), [10, 20, 30], "the shelf keeps the catalogue order for the others");
        assert!(Feed::build_on(today(), &[], &[], &[], 1).feature.is_none());
    }

    /// An item of `GET /v1/releases/new` with catalogue ids: album `album` by artist `artist`.
    fn listed(album: u128, artist: u128, title: &str, released: &str) -> NewRelease {
        NewRelease {
            id: ListedId::Catalogue(Uuid::from_u128(album)),
            title: title.into(),
            artist: ListedArtist {
                id: Some(ListedId::Catalogue(Uuid::from_u128(artist))),
                name: format!("Artista {artist}"),
                fans: None,
            },
            cover_url: Some(format!("https://example.org/{album}.jpg")),
            released_on: Some(released.into()),
            original_released_on: None,
            record_type: RecordType::Album,
            fans: None,
            popularity: None,
            track_count: None,
            followed: false,
        }
    }

    /// An item as the production server sends it: the official catalogue's numbers for album and artist.
    fn official(album: u64, artist: u64, name: &str, title: &str, released: &str) -> NewRelease {
        NewRelease {
            id: ListedId::Official(album),
            artist: ListedArtist { id: Some(ListedId::Official(artist)), name: name.into(), fans: None },
            ..listed(0, 0, title, released)
        }
    }

    fn list(items: Vec<NewRelease>) -> NewReleases {
        NewReleases { from: None, to: None, items }
    }

    #[test]
    fn a_listed_release_joins_its_recent_tracks_by_album_or_by_artist_and_title() {
        let tracks = [
            by(1, 10, 100, "2026-12-01", "2026-11-28"),
            by(2, 10, 100, "2026-12-01", "2026-11-28"),
            // A single without an album among the recent tracks.
            {
                let mut t = single(3, "2026-12-02");
                t.title = "Lucciole (Radio Edit)".into();
                t.artist = ArtistRef::new(Uuid::from_u128(300), "Artista 300");
                t.released_on = Some("2026-12-02".into());
                t
            },
        ];
        let mut same_album = listed(10, 100, "Album 10", "2026-11-28");
        same_album.record_type = RecordType::Ep;
        same_album.track_count = Some(5);
        same_album.artist.fans = Some(70_000);
        same_album.followed = true;
        let mut same_single = listed(77, 300, "Lucciole - radio edit", "2026-12-02");
        same_single.record_type = RecordType::Single;
        let only_listed = listed(40, 400, "Solo nella lista", "2026-12-05");
        let feed = Feed::merged_on(
            today(),
            &tracks,
            Some(&list(vec![same_album, same_single, only_listed])),
            &[],
            &[],
            1,
        );
        assert_eq!(feed.releases.len(), 3, "one release each, no duplicates: {:?}", ids(&feed));
        let album = feed.releases.iter().find(|r| r.id.as_u128() == 10).unwrap();
        assert_eq!(album.tracks.len(), 2, "the recent tracks stay with it");
        assert_eq!((album.kind_label(), album.track_count(), album.fans()), ("EP", Some(5), Some(70_000)));
        assert!(album.followed_by_server() && matches!(album.opens(), Some(Opens::Album(_))));
        let single = feed.releases.iter().find(|r| r.artist.id.as_u128() == 300).unwrap();
        assert_eq!(single.id, track(3).id, "joined by artist and title, it keeps its playable track");
        assert!(!single.is_album && single.listed.is_some() && single.kind_label() == "Singolo");
        assert!(matches!(single.opens(), Some(Opens::Track(t)) if t.id == track(3).id));
        let own = feed.releases.iter().find(|r| r.id.as_u128() == 40).unwrap();
        assert!(own.is_album && own.tracks.is_empty() && own.is_new(), "opens on its album page");
        assert_eq!(own.opens(), Some(Opens::Album(Uuid::from_u128(40))));
        assert_eq!(own.created_at, "2026-12-05", "dated by its release day");
        assert_eq!(own.track_count(), None, "nothing says how many tracks");
    }

    #[test]
    fn the_list_is_checked_again_and_an_old_classic_or_a_reissue_never_enters() {
        let classic = listed(50, 500, "OK Computer", "1997-05-21");
        let mut reissue = listed(51, 501, "Rumours (Remastered)", "2026-12-04");
        reissue.original_released_on = Some("1977-02-04".into());
        let future = listed(52, 502, "Annunciato", "2027-03-01");
        let undated = NewRelease { released_on: None, ..listed(53, 503, "Senza data", "") };
        let good = listed(54, 504, "Nuovo davvero", "2026-12-03");
        let feed = Feed::merged_on(
            today(),
            &[],
            Some(&list(vec![classic, reissue, future, undated, good])),
            &[],
            &[],
            1,
        );
        assert_eq!(ids(&feed), [54], "only the release the novelty gate calls new");
    }

    #[test]
    fn a_listed_date_that_disagrees_with_the_tracks_makes_the_release_not_new() {
        // The recent tracks say 1997; the list says this month: the sources disagree, so it is ambiguous.
        let tracks = [by(1, 10, 100, "2026-12-09", "1997-05-21")];
        let feed = Feed::merged_on(
            today(),
            &tracks,
            Some(&list(vec![listed(10, 100, "Album 10", "2026-12-01")])),
            &[],
            &[],
            1,
        );
        assert_eq!(feed.releases.len(), 1);
        assert!(!feed.releases[0].is_new());
        assert_eq!(feed.releases[0].assessment.status, novelty::Status::NotNew(novelty::Reason::Ambiguous));
    }

    #[test]
    fn a_followed_artists_listed_single_wins_the_hero_over_a_popular_album_and_the_recent_tracks() {
        let tracks = [
            // An old classic indexed yesterday and a new release from the recent tracks.
            by(1, 10, 100, "2026-12-09T10:00:00Z", "1997-05-21"),
            by(2, 20, 200, "2026-12-08T10:00:00Z", "2026-12-08"),
        ];
        let mut popular = listed(30, 300, "Grande album", "2026-12-09");
        popular.artist.fans = Some(9_000_000);
        popular.fans = Some(400_000);
        let mut followed_single = listed(40, 400, "Lucciole", "2026-11-20");
        followed_single.record_type = RecordType::Single;
        followed_single.artist.fans = Some(800);
        let feed = Feed::merged_on(
            today(),
            &tracks,
            Some(&list(vec![popular, followed_single])),
            &[follow(400)],
            &[],
            1,
        );
        let feature = feed.feature.as_ref().unwrap();
        assert_eq!(feature.id.as_u128(), 40, "the followed artist's single leads");
        assert!(feature.is_new() && feature.kind_label() == "Singolo");
        assert_eq!(feed.hero[0].id.as_u128(), 40);
        assert_eq!(ids(&feed), [40, 30, 20, 10], "then the artist with more fans, then the rest");
        assert_eq!(feed.news.len(), 1);
        assert_eq!(feed.news[0].id.as_u128(), 40);
    }

    #[test]
    fn without_the_list_the_feed_is_the_recent_tracks_alone() {
        let tracks = [by(1, 10, 100, "2026-12-09", "2026-12-01"), by(2, 20, 200, "2026-12-08", "1991-09-24")];
        let alone = Feed::build_on(today(), &tracks, &[follow(100)], &[], 1);
        assert_eq!(Feed::merged_on(today(), &tracks, None, &[follow(100)], &[], 1), alone);
        assert_eq!(Feed::merged_on(today(), &tracks, Some(&list(Vec::new())), &[follow(100)], &[], 1), alone);
    }

    #[test]
    fn the_artists_sent_for_new_releases_are_the_played_and_followed_ones_at_most_forty() {
        let followed: Vec<FollowedArtist> = (1..=45).map(follow).collect();
        let stats = [plays(1, 30, 2), plays(2, 7, 9), plays(3, 999, 50)];
        // The official catalogue's id is known for artist 30 only (its sheet was opened).
        let official = |id: Uuid| (id == Uuid::from_u128(30)).then_some(1_191_615);
        let ids = release_artists(&followed, &stats, official);
        assert_eq!(ids.len(), crate::api::releases::MAX_ARTISTS);
        let uuid = |n: u128| Uuid::from_u128(n).to_string();
        assert_eq!(
            ids[..5],
            [uuid(7), uuid(30), "1191615".to_owned(), uuid(999), uuid(1)],
            "the followed ones played first, then the played ones not followed, each with its official id"
        );
        assert_eq!(
            release_artists(&[], &stats, |_| None),
            [uuid(999), uuid(7), uuid(30)],
            "following nobody, the played artists still make the list the listener's"
        );
        assert!(release_artists(&[], &[], |_| None).is_empty());
    }

    /// The production answer (`api::releases::PRODUCTION_SAMPLE`) merged with recent tracks: Jul's single
    /// «Bellissima» is also among the recent tracks (another id), so it is one release that plays the
    /// catalogue track; «Rien à prouver» is known only from the list and opens as an official album.
    #[test]
    fn the_production_list_merges_with_the_recent_tracks_and_opens_its_own_releases_as_official_albums() {
        let body = serde_json::from_str(crate::api::releases::PRODUCTION_SAMPLE).unwrap();
        let list = NewReleases::parse(&body).unwrap();
        let mut bellissima = single(1, "2026-12-03T18:00:00Z");
        bellissima.title = "Bellissima".into();
        bellissima.artist = ArtistRef::new(Uuid::from_u128(0x501), "JUL");
        bellissima.released_on = Some("2026-12-03".into());
        let feed = Feed::merged_on(today(), &[bellissima], Some(&list), &[], &[], 1);
        assert_eq!(
            feed.releases.len(),
            2,
            "{:?}",
            feed.releases.iter().map(|r| &r.title).collect::<Vec<_>>()
        );
        let single = feed.releases.iter().find(|r| r.title == "Bellissima").unwrap();
        assert_eq!(single.id, track(1).id, "the catalogue track, with the list's facts");
        assert_eq!(
            (single.kind_label(), single.fans(), single.album_fans()),
            ("Singolo", Some(11_471_502), Some(108))
        );
        assert!(matches!(single.opens(), Some(Opens::Track(_))) && single.official_artist().is_none());
        let album = feed.releases.iter().find(|r| r.title == "Rien à prouver").unwrap();
        assert!(album.is_new() && !album.is_album && album.tracks.is_empty());
        assert_eq!(album.new_on().unwrap().dotted(), "04.12.2026");
        assert_eq!(album.id.get_version_num(), 0, "a synthetic id, never a catalogue one");
        assert_eq!(album.artist.name, "Jul");
        assert_eq!(album.official_artist(), Some(1_191_615));
        let Some(Opens::Official(sheet)) = album.opens() else { panic!("{:?}", album.opens()) };
        assert_eq!((sheet.id.as_str(), sheet.kind_label()), ("album/1158800201", "Album"));
        assert_eq!(album.track_count(), None, "`track_count` is null in the list");
        // Both are by an artist with 11 million fans: the album's own fans put it first.
        assert_eq!(feed.releases[0].title, "Rien à prouver");
    }

    /// The list's artist has the official catalogue's id: a local follow and local plays recognise them by
    /// name, but only them (a catalogue artist with the same name is someone else).
    #[test]
    fn an_official_artist_is_recognised_by_name_and_a_catalogue_namesake_is_not() {
        let theirs = official(1, 11, "Artista 400", "Dalla lista", "2026-12-01");
        let namesake = by(2, 20, 999, "2026-12-01", "2026-12-02");
        let mut namesake_named = namesake.clone();
        namesake_named.artist.name = "Artista 400".into();
        let feed =
            Feed::merged_on(today(), &[namesake_named], Some(&list(vec![theirs])), &[follow(400)], &[], 1);
        assert_eq!(feed.feature.as_ref().unwrap().title, "Dalla lista", "followed by name, it leads");
        let news: Vec<&str> = feed.news.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(news, ["Dalla lista"], "the catalogue namesake is not news");
    }

    #[test]
    fn the_servers_followed_flag_counts_as_followed() {
        let mut popular = official(1, 11, "Famosa", "Grande album", "2026-12-09");
        popular.artist.fans = Some(9_000_000);
        let mut theirs = official(2, 22, "Seguita", "Piccolo singolo", "2026-11-20");
        theirs.followed = true;
        let feed = Feed::merged_on(today(), &[], Some(&list(vec![popular, theirs])), &[], &[], 1);
        assert_eq!(feed.feature.as_ref().unwrap().title, "Piccolo singolo");
        assert_eq!(feed.news.len(), 1, "a release the server calls followed is news");
    }

    /// Radiohead «No Surprises» as the recent tracks carry it now: a 1998 single of a 1997 album, with a
    /// rank and the artist's fans. Old music, never new, whatever its popularity.
    #[test]
    fn a_popular_old_track_with_its_original_date_is_never_new() {
        let mut t = single(1, "2026-12-09T10:00:00Z");
        t.title = "No Surprises".into();
        t.released_on = Some("1998-01-12".into());
        t.original_released_on = Some("1997-05-21".into());
        t.popularity = Some(936_980);
        t.artist = ArtistRef { fans: Some(4_140_330), ..ArtistRef::new(Uuid::from_u128(9), "Radiohead") };
        let feed = Feed::merged_on(today(), &[t], None, &[], &[], 1);
        let release = &feed.releases[0];
        assert!(!release.is_new());
        assert_eq!(release.released().unwrap().year, 1997, "the original date is the one kept");
        assert!(release.new_on().is_none());
    }

    #[test]
    fn fans_rank_before_the_tracks_popularity_among_new_releases() {
        let mut loud = by(1, 10, 100, "2026-12-01", "2026-11-01");
        loud.popularity = Some(900_000);
        let mut famous = by(2, 20, 200, "2026-12-01", "2026-11-01");
        famous.artist.fans = Some(4_000_000);
        let feed = Feed::build_on(today(), &[loud, famous], &[], &[], 1);
        assert_eq!(ids(&feed), [20, 10]);
    }

    /// A play of `plays` of a track by artist `artist` titled `title`, last played `days_ago` before [`today`].
    fn heard(n: u128, artist: u128, title: &str, plays: u32, days_ago: u64) -> PlayStat {
        let mut stat = self::plays(n, artist, plays);
        stat.track.title = title.into();
        let today = u64::try_from(today().to_days()).unwrap();
        stat.last_played = (today - days_ago) * 86_400;
        stat
    }

    /// A new release of artist `artist` named `name`, with `fans`, released on `released`.
    fn named(n: u128, album: u128, artist: u128, name: &str, fans: Option<u64>, released: &str) -> Track {
        let mut t = by(n, album, artist, "2026-12-01", released);
        t.artist = ArtistRef { fans, ..ArtistRef::new(Uuid::from_u128(artist), name) };
        t
    }

    #[test]
    fn a_hugely_popular_artist_never_played_does_not_lead_over_one_the_listener_plays() {
        let tracks = [
            named(1, 10, 100, "Jul", Some(9_000_000), "2026-12-09"),
            named(2, 20, 200, "Neima Ezza", Some(40_000), "2026-11-20"),
        ];
        let stats = [heard(9, 200, "Casa", 3, 2)];
        for day in 0..7 {
            let today = ReleaseDate::from_days(today().to_days() + day);
            let feed = Feed::build_on(today, &tracks, &[], &stats, 1);
            assert_eq!(ids(&feed), [20, 10], "day {day}");
            assert_eq!(feed.feature.as_ref().unwrap().id.as_u128(), 20, "the played artist leads every day");
        }
    }

    #[test]
    fn an_artist_featured_on_what_the_listener_plays_comes_before_a_stranger() {
        let tracks = [
            named(1, 10, 100, "Jul", Some(9_000_000), "2026-12-09"),
            named(2, 20, 300, "Baby Gang", Some(10_000), "2026-11-20"),
            named(3, 30, 400, "Sconosciuto", None, "2026-12-09"),
        ];
        let stats = [heard(9, 200, "BEBE (feat. Baby Gang)", 5, 1)];
        let feed = Feed::build_on(today(), &tracks, &[], &stats, 1);
        assert_eq!(ids(&feed)[0], 20, "heard next to the listener's artist");
    }

    #[test]
    fn one_artist_cannot_fill_the_first_shelf() {
        let mut tracks: Vec<Track> =
            (0..6).map(|n| named(n + 1, 10 + n, 100, "Jul", Some(9_000_000), "2026-12-09")).collect();
        tracks.extend(
            (0..5).map(|n| named(20 + n, 30 + n, 200 + n, &format!("Altro {n}"), Some(1_000), "2026-12-08")),
        );
        let feed = Feed::build_on(today(), &tracks, &[], &[], 1);
        let shelf: Vec<&str> =
            feed.releases.iter().take(ARTIST_SPREAD).map(|r| r.artist.name.as_str()).collect();
        assert_eq!(shelf.iter().filter(|name| **name == "Jul").count(), 1, "{shelf:?}");
        assert_eq!(feed.releases.len(), 11, "nothing is dropped, only spread");
        let hero: Vec<&str> = feed.hero.iter().map(|r| r.artist.name.as_str()).collect();
        assert!(hero.iter().filter(|name| **name == "Jul").count() <= 1, "{hero:?}");
    }

    #[test]
    fn the_lead_turns_each_day_among_the_top_strangers_and_holds_within_a_day() {
        let tracks = [
            named(1, 10, 100, "Uno", Some(1_000), "2026-12-09"),
            named(2, 20, 200, "Due", Some(1_000), "2026-12-08"),
            named(3, 30, 300, "Tre", Some(1_000), "2026-12-07"),
            named(4, 40, 400, "Quattro", Some(1_000), "2026-12-06"),
        ];
        let lead_on = |day: i64| {
            let today = ReleaseDate::from_days(today().to_days() + day);
            Feed::build_on(today, &tracks, &[], &[], 1).feature.unwrap().id.as_u128()
        };
        let leads: Vec<u128> = (0..3).map(lead_on).collect();
        let mut distinct = leads.clone();
        distinct.sort_unstable();
        assert_eq!(distinct, [10, 20, 30], "three days, three leads among the top three: {leads:?}");
        assert_eq!(lead_on(0), lead_on(0), "the same day, the same lead");
        assert_eq!(lead_on(0), lead_on(3), "it comes back after the rotation");
    }

    #[test]
    fn recent_plays_weigh_more_than_old_ones() {
        let tracks = [
            named(1, 10, 100, "Vecchio", None, "2026-12-01"),
            named(2, 20, 200, "Attuale", None, "2026-12-01"),
        ];
        let stats = [heard(8, 100, "Ieri", 10, 365), heard(9, 200, "Oggi", 4, 0)];
        let feed = Feed::build_on(today(), &tracks, &[], &stats, 1);
        assert_eq!(ids(&feed), [20, 10], "4 plays today pass 10 plays a year ago");
    }

    #[test]
    fn featured_artists_are_read_from_the_title() {
        assert_eq!(featured("BEBE (feat. Baby Gang)"), ["babygang"]);
        assert_eq!(featured("Calle [ft. Capo Plaza & Sacky]"), ["capoplaza", "sacky"]);
        assert_eq!(featured("Song (with A, B x C)"), ["a", "b", "c"]);
        assert!(featured("Dance with me").is_empty());
        assert!(featured("Left behind").is_empty());
        assert!(featured("Casa").is_empty());
    }

    #[test]
    fn excluded_tracks_do_not_influence_feed_taste_mixes_or_top_tracks() {
        let t1 = named(1, 10, 100, "Escluso", None, "2026-12-01");
        let t2 = named(2, 20, 200, "Incluso", None, "2026-12-01");
        let t3 = named(3, 30, 100, "AltroEscluso", None, "2026-12-02");
        let stats = [
            PlayStat { track: t1.clone(), plays: 50, last_played: 1_700_000_000 },
            PlayStat { track: t2.clone(), plays: 2, last_played: 1_700_000_000 },
        ];
        let excluded = HashSet::from([t1.id]);
        let feed = Feed::merged_on_excluding(
            today(),
            &[t1.clone(), t2.clone(), t3],
            None,
            &[],
            &stats,
            &excluded,
            7,
        );
        assert_eq!(feed.top.len(), 1);
        assert_eq!(feed.top[0].track.id, t2.id);
        for mix in &feed.mixes {
            assert!(mix.tracks.iter().all(|t| !excluded.contains(&t.id)));
        }
        assert_eq!(feed.feature.as_ref().map(|r| r.id), Some(Uuid::from_u128(20)));
        assert_eq!(release_artists_excluding(&[], &stats, &excluded, |_| None), [t2.artist.id.to_string()]);
        assert_eq!(popular_excluding(&[t1.clone(), t2.clone()], &stats, &excluded, 1)[0].id, t2.id);
    }
}
