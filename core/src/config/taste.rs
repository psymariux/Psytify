//! What the app learns from whoever listens, only on this computer: the followed artists, the saved albums,
//! how many plays each track has and the "mixes" that come from them. The backend has no users for
//! this, so everything lives in the configuration file; each list has a cap.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::Track;
use crate::api::models::ArtistRef;

/// Followed artists at most.
pub const MAX_FOLLOWED: usize = 200;
/// Saved albums at most.
pub const MAX_SAVED_ALBUMS: usize = 200;
/// Tracks whose plays are remembered.
pub const MAX_STATS: usize = 150;
/// Tracks of a mix.
pub const MIX_SIZE: usize = 24;

/// A followed artist, with what is needed to show them without asking the backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowedArtist {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// An album saved in the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAlbum {
    pub id: Uuid,
    pub title: String,
    pub artist: ArtistRef,
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// How many times a track has played, and when the last time was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayStat {
    pub track: Track,
    pub plays: u32,
    /// Seconds since 1970.
    pub last_played: u64,
}

/// An artist with their plays, for «i tuoi artisti» and the mixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistTaste {
    pub artist: ArtistRef,
    pub plays: u32,
    pub cover_url: Option<String>,
}

/// A mix: a name, the tracks and the artist names to show below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mix {
    pub title: String,
    pub subtitle: String,
    pub tracks: Vec<Track>,
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Changes the cover of the tracks the catalog has just sent back with another one (or none).
/// `true` if something changed.
pub fn patch_covers(tracks: &mut [Track], fresh: &HashMap<Uuid, Option<String>>) -> bool {
    let mut changed = false;
    for track in tracks {
        if let Some(cover) = fresh.get(&track.id)
            && track.cover_url != *cover
        {
            track.cover_url = cover.clone();
            changed = true;
        }
    }
    changed
}

/// Follows or stops following. Returns `true` if it is now followed.
pub fn toggle_follow(followed: &mut Vec<FollowedArtist>, artist: FollowedArtist) -> bool {
    match followed.iter().position(|a| a.id == artist.id) {
        Some(at) => {
            followed.remove(at);
            false
        }
        None => {
            followed.insert(0, artist);
            followed.truncate(MAX_FOLLOWED);
            true
        }
    }
}

/// Saves or removes an album. Returns `true` if it is now saved.
pub fn toggle_saved_album(saved: &mut Vec<SavedAlbum>, album: SavedAlbum) -> bool {
    match saved.iter().position(|a| a.id == album.id) {
        Some(at) => {
            saved.remove(at);
            false
        }
        None => {
            saved.insert(0, album);
            saved.truncate(MAX_SAVED_ALBUMS);
            true
        }
    }
}

/// Counts a play. The list stays sorted (more plays first, on a tie the most recent) and
/// capped: whoever has few and old plays leaves first.
pub fn count_play(stats: &mut Vec<PlayStat>, track: &Track, now: u64) {
    match stats.iter_mut().find(|s| s.track.id == track.id) {
        Some(stat) => {
            stat.plays = stat.plays.saturating_add(1);
            stat.last_played = now;
            stat.track = track.clone();
        }
        None => stats.push(PlayStat { track: track.clone(), plays: 1, last_played: now }),
    }
    stats.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.last_played.cmp(&a.last_played)));
    stats.truncate(MAX_STATS);
}

/// The most played tracks, from the first.
pub fn top_tracks(stats: &[PlayStat], count: usize) -> Vec<&PlayStat> {
    stats.iter().take(count).collect()
}

/// The most played artists: the plays of their tracks added up.
pub fn top_artists(stats: &[PlayStat]) -> Vec<ArtistTaste> {
    let mut artists: Vec<ArtistTaste> = Vec::new();
    for stat in stats {
        match artists.iter_mut().find(|a| a.artist.id == stat.track.artist.id) {
            Some(known) => {
                known.plays = known.plays.saturating_add(stat.plays);
                if known.cover_url.is_none() {
                    known.cover_url.clone_from(&stat.track.cover_url);
                }
            }
            None => artists.push(ArtistTaste {
                artist: stat.track.artist.clone(),
                plays: stat.plays,
                cover_url: stat.track.cover_url.clone(),
            }),
        }
    }
    artists.sort_by(|a, b| b.plays.cmp(&a.plays).then_with(|| a.artist.name.cmp(&b.artist.name)));
    artists
}

/// Total plays, for the line "hai ascoltato N brani".
pub fn total_plays(stats: &[PlayStat]) -> u64 {
    stats.iter().map(|s| u64::from(s.plays)).sum()
}

/// A minimal random number generator (xorshift): enough to shuffle, and the seed makes it
/// repeatable in tests.
struct Shuffler(u64);

impl Shuffler {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            let other = (self.next() % (at as u64 + 1)) as usize;
            items.swap(at, other);
        }
    }
}

/// Shuffles `items` in a repeatable way: the same seed gives the same order.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    Shuffler(seed | 1).shuffle(items);
}

/// The queue of a "radio" started from `start`: the track, then other tracks of the same artist and
/// a few tracks of other artists to discover, shuffled. `own` are the artist's tracks, `pool` the
/// catalogo recente.
pub fn radio(start: &Track, own: &[Track], pool: &[Track], size: usize, seed: u64) -> Vec<Track> {
    let mut rng = Shuffler(seed | 1);
    let mut same: Vec<Track> = own.iter().filter(|t| t.id != start.id).cloned().collect();
    rng.shuffle(&mut same);
    let mut other: Vec<Track> =
        pool.iter().filter(|t| t.id != start.id && t.artist.id != start.artist.id).cloned().collect();
    rng.shuffle(&mut other);
    // Two thirds from the same artist, the rest from others: the radio stays recognisable but varies.
    let from_others = (size.saturating_sub(1) / 3).min(other.len());
    let from_same = size.saturating_sub(1).saturating_sub(from_others).min(same.len());
    let mut queue = vec![start.clone()];
    queue.extend(same.into_iter().take(from_same));
    queue.extend(other.into_iter().take(from_others));
    queue
}

/// The tracks automatic playback adds after `last` (the end of the queue): a radio from its artist, without
/// anything in `skip` (the queue, the recently played) and without repeats. Two thirds come from the artist's
/// own tracks `own` and the rest from other artists of `pool` to discover, mixed; what one side lacks, the other
/// fills, up to `count`.
pub fn autoplay(
    last: &Track,
    own: &[Track],
    pool: &[Track],
    skip: &HashSet<Uuid>,
    count: usize,
    seed: u64,
) -> Vec<Track> {
    let mut rng = Shuffler(seed | 1);
    let mut seen: HashSet<Uuid> = skip.clone();
    seen.insert(last.id);
    // The artist's own page is authoritative for "the same voice"; the pool only brings other artists.
    let mut same: Vec<Track> = own.iter().filter(|t| seen.insert(t.id)).cloned().collect();
    let mut other: Vec<Track> =
        pool.iter().filter(|t| t.artist.id != last.artist.id && seen.insert(t.id)).cloned().collect();
    rng.shuffle(&mut same);
    rng.shuffle(&mut other);
    let from_others = (count / 3).min(other.len());
    let from_same = count.saturating_sub(from_others).min(same.len());
    let mut picked: Vec<Track> = same.drain(..from_same).collect();
    picked.extend(other.drain(..from_others));
    // One side was short: the other gives what it has left.
    let room = count.saturating_sub(picked.len());
    picked.extend(other.into_iter().chain(same).take(room));
    rng.shuffle(&mut picked);
    picked
}

/// Up to `count` mixes, one for each of your most played artists: that artist's tracks
/// (the ones you listened to first, then the rest of the catalog), shuffled, with a few
/// tracks of other artists to discover at the end. `pool` is the recent catalog.
pub fn mixes(stats: &[PlayStat], pool: &[Track], count: usize, seed: u64) -> Vec<Mix> {
    let mut rng = Shuffler(seed | 1);
    let mut result = Vec::new();
    for taste in top_artists(stats).into_iter().take(count) {
        let mut own: Vec<Track> = Vec::new();
        let heard = stats.iter().map(|s| &s.track);
        for track in heard.chain(pool.iter()) {
            if track.artist.id == taste.artist.id && !own.iter().any(|t| t.id == track.id) {
                own.push(track.clone());
            }
        }
        rng.shuffle(&mut own);
        let mut others: Vec<Track> =
            pool.iter().filter(|t| t.artist.id != taste.artist.id).cloned().collect();
        rng.shuffle(&mut others);
        let room = MIX_SIZE.saturating_sub(own.len()).min(others.len());
        let mut tracks = own;
        tracks.extend(others.into_iter().take(room.min(MIX_SIZE / 3)));
        tracks.truncate(MIX_SIZE);
        if tracks.len() < 2 {
            continue;
        }
        let mut names: Vec<&str> = Vec::new();
        for track in &tracks {
            if !names.contains(&track.artist.name.as_str()) {
                names.push(&track.artist.name);
            }
        }
        let subtitle = match names.len() {
            0 | 1 => taste.artist.name.clone(),
            2 => format!("{} e {}", names[0], names[1]),
            n => format!("{}, {} e altri {}", names[0], names[1], n - 2),
        };
        result.push(Mix { title: format!("Mix di {}", taste.artist.name), subtitle, tracks });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures::track;

    fn artist(n: u128) -> FollowedArtist {
        FollowedArtist { id: Uuid::from_u128(n), name: format!("Artista {n}"), cover_url: None }
    }

    #[test]
    fn following_twice_unfollows_and_the_newest_comes_first() {
        let mut followed = Vec::new();
        assert!(toggle_follow(&mut followed, artist(1)));
        assert!(toggle_follow(&mut followed, artist(2)));
        assert_eq!(followed[0].id, artist(2).id);
        assert!(!toggle_follow(&mut followed, artist(2)));
        assert_eq!(followed.len(), 1);
    }

    #[test]
    fn covers_follow_the_catalogue() {
        let with = |n, cover: &str| Track { cover_url: Some(cover.to_owned()), ..track(n) };
        let mut saved = vec![with(1, "onda"), with(2, "vera"), with(3, "altra")];
        let fresh =
            HashMap::from([(Uuid::from_u128(1), None), (Uuid::from_u128(2), Some("vera".to_owned()))]);
        assert!(patch_covers(&mut saved, &fresh));
        assert_eq!(saved[0].cover_url, None, "l'onda di Archive non è più una copertina");
        assert_eq!(saved[1].cover_url.as_deref(), Some("vera"));
        assert_eq!(saved[2].cover_url.as_deref(), Some("altra"), "un brano non riletto resta com'è");
        assert!(!patch_covers(&mut saved, &fresh), "la seconda volta non cambia nulla");
    }

    #[test]
    fn the_followed_list_is_capped() {
        let mut followed = Vec::new();
        for n in 0..(MAX_FOLLOWED as u128 + 10) {
            toggle_follow(&mut followed, artist(n));
        }
        assert_eq!(followed.len(), MAX_FOLLOWED);
    }

    #[test]
    fn saving_an_album_twice_removes_it() {
        let mut saved = Vec::new();
        let album = SavedAlbum {
            id: Uuid::from_u128(7),
            title: "Banchi".into(),
            artist: ArtistRef { id: Uuid::from_u128(1), name: "Marea".into() },
            cover_url: None,
        };
        assert!(toggle_saved_album(&mut saved, album.clone()));
        assert!(!toggle_saved_album(&mut saved, album));
        assert!(saved.is_empty());
    }

    #[test]
    fn plays_are_counted_and_the_most_played_comes_first() {
        let mut stats = Vec::new();
        count_play(&mut stats, &track(1), 100);
        count_play(&mut stats, &track(2), 200);
        count_play(&mut stats, &track(1), 300);
        assert_eq!((stats[0].track.id, stats[0].plays), (track(1).id, 2));
        assert_eq!(total_plays(&stats), 3);
    }

    #[test]
    fn equal_plays_put_the_latest_first() {
        let mut stats = Vec::new();
        count_play(&mut stats, &track(1), 100);
        count_play(&mut stats, &track(2), 200);
        assert_eq!(stats[0].track.id, track(2).id);
    }

    #[test]
    fn the_stats_are_capped_and_keep_the_most_played() {
        let mut stats = Vec::new();
        for _ in 0..5 {
            count_play(&mut stats, &track(1), 1);
        }
        for n in 2..(MAX_STATS as u128 + 20) {
            count_play(&mut stats, &track(n), n as u64);
        }
        assert_eq!(stats.len(), MAX_STATS);
        assert_eq!(stats[0].track.id, track(1).id);
    }

    #[test]
    fn artists_sum_the_plays_of_their_tracks() {
        let mut one = track(1);
        let mut two = track(2);
        let mut three = track(3);
        let marea = ArtistRef { id: Uuid::from_u128(50), name: "Marea".into() };
        one.artist = marea.clone();
        two.artist = marea.clone();
        three.artist = ArtistRef { id: Uuid::from_u128(60), name: "Sale".into() };
        let mut stats = Vec::new();
        for t in [&one, &two, &three, &three] {
            count_play(&mut stats, t, 1);
        }
        let top = top_artists(&stats);
        assert_eq!((top[0].artist.id, top[0].plays), (marea.id, 2));
        assert_eq!(top.len(), 2);
    }

    #[test]
    fn a_mix_is_made_of_the_artist_and_a_few_others() {
        let marea = ArtistRef { id: Uuid::from_u128(50), name: "Marea".into() };
        let mut pool: Vec<Track> = (1..=30).map(track).collect();
        for t in pool.iter_mut().take(10) {
            t.artist = marea.clone();
        }
        let mut stats = Vec::new();
        count_play(&mut stats, &pool[0], 1);
        let mixes = mixes(&stats, &pool, 3, 9);
        assert_eq!(mixes.len(), 1);
        let mix = &mixes[0];
        assert_eq!(mix.title, "Mix di Marea");
        assert!(mix.tracks.len() <= MIX_SIZE);
        assert!(mix.tracks.iter().filter(|t| t.artist.id == marea.id).count() >= 10);
    }

    #[test]
    fn a_radio_starts_with_its_track_and_mixes_in_others() {
        let marea = ArtistRef { id: Uuid::from_u128(50), name: "Marea".into() };
        let mut pool: Vec<Track> = (1..=40).map(track).collect();
        for t in pool.iter_mut().take(15) {
            t.artist = marea.clone();
        }
        let own: Vec<Track> = pool.iter().take(15).cloned().collect();
        let queue = radio(&own[0], &own, &pool, 13, 7);
        assert_eq!(queue[0].id, own[0].id);
        assert_eq!(queue.len(), 13);
        let others = queue.iter().filter(|t| t.artist.id != marea.id).count();
        assert!(others >= 3, "{others}");
        let mut ids: Vec<_> = queue.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), queue.len(), "no repeats");
    }

    #[test]
    fn autoplay_skips_what_is_queued_or_recent_and_never_repeats() {
        let marea = ArtistRef { id: Uuid::from_u128(50), name: "Marea".into() };
        let mut pool: Vec<Track> = (1..=40).map(track).collect();
        for t in pool.iter_mut().take(15) {
            t.artist = marea.clone();
        }
        let own: Vec<Track> = pool.iter().take(15).cloned().collect();
        let skip: HashSet<Uuid> = own.iter().skip(1).take(4).map(|t| t.id).collect();
        let picked = autoplay(&own[0], &own, &pool, &skip, 10, 7);
        assert_eq!(picked.len(), 10);
        assert!(picked.iter().all(|t| t.id != own[0].id && !skip.contains(&t.id)));
        let mut ids: Vec<_> = picked.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), picked.len(), "no repeats");
        let same = picked.iter().filter(|t| t.artist.id == marea.id).count();
        assert!((6..10).contains(&same), "two thirds from the artist, the rest to discover: {same}");
    }

    #[test]
    fn autoplay_with_a_short_side_is_filled_by_the_other() {
        let last = track(1);
        let others: Vec<Track> = (2..=30).map(track).filter(|t| t.artist.id != last.artist.id).collect();
        let picked = autoplay(&last, &[], &others, &HashSet::new(), 10, 3);
        assert_eq!(picked.len(), 10.min(others.len()));
        assert!(autoplay(&last, &[], &[], &HashSet::new(), 10, 3).is_empty());
        let all: HashSet<Uuid> = others.iter().map(|t| t.id).collect();
        assert!(autoplay(&last, &[], &others, &all, 10, 3).is_empty(), "everything is skipped");
    }

    #[test]
    fn a_radio_with_nothing_else_is_just_the_track() {
        let only = track(1);
        let alone = std::slice::from_ref(&only);
        assert_eq!(radio(&only, alone, alone, 20, 1).len(), 1);
    }

    #[test]
    fn shuffling_is_repeatable_and_keeps_every_item() {
        let mut a: Vec<u32> = (0..20).collect();
        let mut b = a.clone();
        shuffle(&mut a, 3);
        shuffle(&mut b, 3);
        assert_eq!(a, b);
        a.sort_unstable();
        assert_eq!(a, (0..20).collect::<Vec<u32>>());
    }

    #[test]
    fn a_mix_needs_at_least_two_tracks() {
        let mut stats = Vec::new();
        count_play(&mut stats, &track(1), 1);
        assert!(mixes(&stats, &[], 3, 1).is_empty());
    }

    #[test]
    fn the_same_seed_gives_the_same_mix() {
        let pool: Vec<Track> = (1..=20).map(track).collect();
        let mut stats = Vec::new();
        count_play(&mut stats, &pool[0], 1);
        assert_eq!(mixes(&stats, &pool, 1, 5), mixes(&stats, &pool, 1, 5));
    }
}
