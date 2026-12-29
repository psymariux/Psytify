//! Personalized Mixes engine: generates Daily Mixes (1-3), Mix Scoperta, Mix Energia,
//! Mix Notturno, Mix I Tuoi Classici, and Artist Mixes from listening stats, catalog pool,
//! followed artists, and recent tracks.

use std::collections::HashSet;
use std::sync::Arc;

use uuid::Uuid;

use crate::api::Track;
use crate::config::taste::{self, FollowedArtist, PlayStat};
use crate::state::library::LibraryView;

const PERSONAL_MIX_SIZE: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixKind {
    Daily,
    Discovery,
    Energy,
    Night,
    Classics,
    Artist,
}

impl MixKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Daily => "Daily Mix",
            Self::Discovery => "Scoperta",
            Self::Energy => "Energia",
            Self::Night => "Notturno",
            Self::Classics => "Classici",
            Self::Artist => "Artista",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalMix {
    pub id: String,
    pub kind: MixKind,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub tracks: Arc<[Track]>,
    pub covers: Vec<String>,
}

/// Builds all personalized mixes from the current [`LibraryView`] and session seed. Of the catalogue only the songs of
/// the listener's own artists take part: the rest is what the server's other users brought in, and says nothing of who
/// listens here. Without plays, likes or followed artists there is nothing to mix.
pub fn build_personal_mixes(library: &LibraryView, seed: u64) -> Vec<PersonalMix> {
    let excluded = library.excluded_taste_ids();
    let own = library
        .stats
        .iter()
        .map(|stat| &stat.track)
        .chain(library.liked.iter())
        .chain(library.recent.iter())
        .filter(|track| !excluded.contains(&track.id))
        .map(|track| track.artist.id);
    let artists: HashSet<Uuid> = own.chain(library.followed.iter().map(|artist| artist.id)).collect();
    let pool: Vec<Track> = library
        .feed_source
        .iter()
        .flat_map(|tracks| tracks.iter())
        .filter(|track| artists.contains(&track.artist.id))
        .cloned()
        .collect();
    build_personal_mixes_from_excluding(
        &library.stats,
        &library.recent,
        &library.liked,
        &library.followed,
        &pool,
        &excluded,
        seed,
    )
}

/// Pure generator from explicit inputs (testable without constructing a full `LibraryView`).
pub fn build_personal_mixes_from(
    stats: &[PlayStat],
    recent: &[Track],
    liked: &[Track],
    followed: &[FollowedArtist],
    pool: &[Track],
    seed: u64,
) -> Vec<PersonalMix> {
    build_personal_mixes_from_excluding(stats, recent, liked, followed, pool, &HashSet::new(), seed)
}

/// Like [`build_personal_mixes_from`], excluding every track ID in `excluded` from stats, recent,
/// liked, and catalog candidate pools.
pub fn build_personal_mixes_from_excluding(
    stats: &[PlayStat],
    recent: &[Track],
    liked: &[Track],
    followed: &[FollowedArtist],
    pool: &[Track],
    excluded: &HashSet<Uuid>,
    seed: u64,
) -> Vec<PersonalMix> {
    let stats = taste::filter_stats(stats, excluded);
    let recent = taste::filter_tracks(recent, excluded);
    let liked = taste::filter_tracks(liked, excluded);
    let pool = taste::filter_tracks(pool, excluded);
    let mut mixes = Vec::new();
    let all_pool = collect_unique_pool(&stats, &recent, &liked, &pool);
    if all_pool.len() < 2 {
        return mixes;
    }

    // Collect anchor artists from top played + followed + catalog pool.
    let mut anchor_artists: Vec<(Uuid, String)> =
        taste::top_artists(&stats).into_iter().map(|a| (a.artist.id, a.artist.name)).collect();
    for f in followed {
        if !anchor_artists.iter().any(|(id, _)| *id == f.id) {
            anchor_artists.push((f.id, f.name.clone()));
        }
    }
    for t in &all_pool {
        if !anchor_artists.iter().any(|(id, _)| *id == t.artist.id) {
            anchor_artists.push((t.artist.id, t.artist.name.clone()));
        }
    }

    // 1. Daily Mix 1, 2, 3
    for slot in 0..3 {
        let cluster_artists: Vec<(Uuid, String)> =
            anchor_artists.iter().skip(slot).step_by(3).take(3).cloned().collect();
        let mut tracks: Vec<Track> = all_pool
            .iter()
            .filter(|t| cluster_artists.iter().any(|(id, _)| *id == t.artist.id))
            .cloned()
            .collect();
        taste::shuffle(&mut tracks, seed.wrapping_add(slot as u64 + 1));
        fill_from_pool(&mut tracks, &all_pool, PERSONAL_MIX_SIZE, seed.wrapping_add(10 + slot as u64));
        if tracks.len() >= 2 {
            let names = artist_summary(&tracks);
            mixes.push(PersonalMix {
                id: format!("daily-{}", slot + 1),
                kind: MixKind::Daily,
                title: format!("Daily Mix {}", slot + 1),
                subtitle: names.clone(),
                description:
                    "La tua selezione quotidiana, costruita sui tuoi ascolti e sugli artisti che segui."
                        .to_owned(),
                covers: covers_with_lead(
                    &tracks,
                    cluster_artists.iter().find_map(|(id, _)| portrait_of(followed, *id)),
                ),
                tracks: Arc::from(tracks),
            });
        }
    }

    // 2. Mix Scoperta (discovery: prioritize tracks not in stats/recent)
    let known: HashSet<Uuid> = stats.iter().map(|s| s.track.id).chain(recent.iter().map(|t| t.id)).collect();
    let mut discovery: Vec<Track> = pool.iter().filter(|t| !known.contains(&t.id)).cloned().collect();
    if discovery.len() < 2 {
        discovery = all_pool.clone();
    }
    taste::shuffle(&mut discovery, seed.wrapping_add(101));
    discovery.truncate(PERSONAL_MIX_SIZE);
    if discovery.len() >= 2 {
        let subtitle = artist_summary(&discovery);
        mixes.push(PersonalMix {
            id: "discovery".to_owned(),
            kind: MixKind::Discovery,
            title: "Mix Scoperta".to_owned(),
            subtitle,
            description: "Nuovi brani e voci da scoprire fuori dai tuoi ascolti abituali.".to_owned(),
            covers: covers_with_lead(&discovery, None),
            tracks: Arc::from(discovery),
        });
    }

    // 3. Mix Energia (upbeat / shorter punchy tracks)
    let mut energy: Vec<Track> =
        all_pool.iter().filter(|t| (90_000..=260_000).contains(&t.duration_ms)).cloned().collect();
    if energy.len() < 4 {
        energy = all_pool.clone();
    }
    taste::shuffle(&mut energy, seed.wrapping_add(202));
    energy.truncate(PERSONAL_MIX_SIZE);
    if energy.len() >= 2 {
        mixes.push(PersonalMix {
            id: "energy".to_owned(),
            kind: MixKind::Energy,
            title: "Mix Energia".to_owned(),
            subtitle: artist_summary(&energy),
            description: "Ritmo sostenuto e brani pieni di carica per tenerti in movimento.".to_owned(),
            covers: covers_with_lead(&energy, None),
            tracks: Arc::from(energy),
        });
    }

    // 4. Mix Notturno (longer / atmospheric tracks, reversed order)
    let mut night: Vec<Track> = all_pool.iter().filter(|t| t.duration_ms >= 210_000).cloned().collect();
    if night.len() < 4 {
        night = all_pool.clone();
    }
    taste::shuffle(&mut night, seed.wrapping_add(303));
    night.truncate(PERSONAL_MIX_SIZE);
    if night.len() >= 2 {
        mixes.push(PersonalMix {
            id: "night".to_owned(),
            kind: MixKind::Night,
            title: "Mix Notturno".to_owned(),
            subtitle: artist_summary(&night),
            description: "Suoni avvolgenti e brani distesi per gli ascolti a tarda ora.".to_owned(),
            covers: covers_with_lead(&night, None),
            tracks: Arc::from(night),
        });
    }

    // 5. Mix I Tuoi Classici (most played + liked)
    let mut classics = Vec::new();
    let mut seen_classics = HashSet::new();
    for stat in stats.iter() {
        if seen_classics.insert(stat.track.id) {
            classics.push(stat.track.clone());
        }
    }
    for track in liked.iter() {
        if seen_classics.insert(track.id) {
            classics.push(track.clone());
        }
    }
    if classics.len() < 2 {
        for track in recent.iter() {
            if seen_classics.insert(track.id) {
                classics.push(track.clone());
            }
        }
    }
    classics.truncate(PERSONAL_MIX_SIZE);
    if classics.len() >= 2 {
        mixes.push(PersonalMix {
            id: "classics".to_owned(),
            kind: MixKind::Classics,
            title: "I Tuoi Classici".to_owned(),
            subtitle: artist_summary(&classics),
            description: "I tuoi brani più ascoltati e i preferiti di sempre.".to_owned(),
            covers: covers_with_lead(&classics, None),
            tracks: Arc::from(classics),
        });
    }

    // 6. Artist Mixes (up to 4)
    let mut artist_mix_count = 0usize;
    for (artist_id, artist_name) in &anchor_artists {
        if artist_mix_count >= 4 {
            break;
        }
        let own_count = all_pool.iter().filter(|t| t.artist.id == *artist_id).count();
        if own_count == 0 {
            continue;
        }
        let mut tracks: Vec<Track> = all_pool.iter().filter(|t| t.artist.id == *artist_id).cloned().collect();
        taste::shuffle(&mut tracks, seed.wrapping_add(400 + artist_mix_count as u64));
        fill_from_pool(
            &mut tracks,
            &all_pool,
            PERSONAL_MIX_SIZE,
            seed.wrapping_add(500 + artist_mix_count as u64),
        );
        if tracks.len() >= 2 {
            mixes.push(PersonalMix {
                id: format!("artist-{artist_id}"),
                kind: MixKind::Artist,
                title: format!("Mix di {artist_name}"),
                subtitle: artist_summary(&tracks),
                description: format!("Brani di {artist_name} e suoni affini scelti per te."),
                covers: covers_with_lead(&tracks, portrait_of(followed, *artist_id)),
                tracks: Arc::from(tracks),
            });
            artist_mix_count += 1;
        }
    }

    mixes
}

fn collect_unique_pool(stats: &[PlayStat], recent: &[Track], liked: &[Track], pool: &[Track]) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for track in stats.iter().map(|s| &s.track).chain(liked.iter()).chain(recent.iter()).chain(pool.iter()) {
        if seen.insert(track.id) {
            out.push(track.clone());
        }
    }
    out
}

fn fill_from_pool(tracks: &mut Vec<Track>, pool: &[Track], limit: usize, seed: u64) {
    if tracks.len() >= limit {
        tracks.truncate(limit);
        return;
    }
    let mut seen: HashSet<Uuid> = tracks.iter().map(|t| t.id).collect();
    let mut extra: Vec<Track> = pool.iter().filter(|t| seen.insert(t.id)).cloned().collect();
    taste::shuffle(&mut extra, seed);
    let room = limit.saturating_sub(tracks.len());
    tracks.extend(extra.into_iter().take(room));
}

/// The portrait of a followed artist, when the library knows one.
fn portrait_of(followed: &[FollowedArtist], artist: Uuid) -> Option<&str> {
    followed
        .iter()
        .find(|f| f.id == artist)
        .and_then(|f| f.cover_url.as_deref())
        .filter(|url| !url.is_empty())
}

/// The artwork of a mix, best first and without repeats: the lead artist's portrait (when there is one), then
/// the covers of the tracks in order, at most four. The first is the one the Home's card draws full bleed.
fn covers_with_lead(tracks: &[Track], lead: Option<&str>) -> Vec<String> {
    let mut covers: Vec<String> = Vec::new();
    let candidates = lead.into_iter().chain(tracks.iter().filter_map(|track| track.cover_url.as_deref()));
    for url in candidates {
        if !url.is_empty() && !covers.iter().any(|known| known == url) {
            covers.push(url.to_owned());
            if covers.len() >= 4 {
                break;
            }
        }
    }
    covers
}

fn artist_summary(tracks: &[Track]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for track in tracks {
        if !names.contains(&track.artist.name.as_str()) {
            names.push(&track.artist.name);
        }
    }
    match names.len() {
        0 => String::new(),
        1 => names[0].to_owned(),
        2 => format!("{} e {}", names[0], names[1]),
        n => format!("{}, {} e altri {}", names[0], names[1], n - 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;
    use crate::api::models::fixtures::track;

    #[test]
    fn generates_daily_discovery_energy_night_classics_and_artist_mixes() {
        let mut pool: Vec<Track> = (1..=24).map(track).collect();
        for (ix, item) in pool.iter_mut().enumerate() {
            let group = (ix % 4) as u128 + 1;
            item.artist = ArtistRef::new(Uuid::from_u128(100 + group), format!("Artista {group}"));
            item.duration_ms = if ix % 2 == 0 { 180_000 } else { 250_000 };
            item.cover_url = Some(format!("https://cdn.example/{group}.jpg"));
        }
        let stats = vec![
            PlayStat { track: pool[0].clone(), plays: 5, last_played: 1_700_000_000 },
            PlayStat { track: pool[1].clone(), plays: 3, last_played: 1_700_000_100 },
        ];
        let mixes = build_personal_mixes_from(&stats, &[], &pool[..2], &[], &pool, 42);
        assert!(mixes.iter().any(|m| m.kind == MixKind::Daily && m.title == "Daily Mix 1"));
        assert!(mixes.iter().any(|m| m.kind == MixKind::Discovery && m.title == "Mix Scoperta"));
        assert!(mixes.iter().any(|m| m.kind == MixKind::Energy && m.title == "Mix Energia"));
        assert!(mixes.iter().any(|m| m.kind == MixKind::Night && m.title == "Mix Notturno"));
        assert!(mixes.iter().any(|m| m.kind == MixKind::Classics && m.title == "I Tuoi Classici"));
        assert!(mixes.iter().any(|m| m.kind == MixKind::Artist));
        for mix in &mixes {
            assert!(mix.tracks.len() >= 2);
            assert!(!mix.covers.is_empty());
        }
    }

    #[test]
    fn what_other_users_brought_to_the_server_is_not_mixed() {
        let theirs = ArtistRef::new(Uuid::from_u128(900), "Di altri".to_owned());
        let mut pool: Vec<Track> = (1..=20).map(track).collect();
        for item in &mut pool[4..] {
            item.artist = theirs.clone();
        }
        for item in &mut pool[..4] {
            item.artist = ArtistRef::new(Uuid::from_u128(100), "Mio".to_owned());
        }
        let nobody = LibraryView { feed_source: Some(Arc::from(pool.clone())), ..LibraryView::default() };
        assert!(build_personal_mixes(&nobody, 1).is_empty(), "nothing is known of the listener");

        let someone = LibraryView { liked: vec![pool[0].clone()].into(), ..nobody };
        let mixes = build_personal_mixes(&someone, 1);
        assert!(!mixes.is_empty());
        for mix in &mixes {
            assert!(mix.tracks.iter().all(|t| t.artist.id != theirs.id), "{}", mix.title);
        }
    }

    #[test]
    fn the_lead_portrait_comes_first_and_covers_do_not_repeat() {
        let mut tracks: Vec<Track> = (1..=6).map(track).collect();
        for (ix, item) in tracks.iter_mut().enumerate() {
            item.cover_url = Some(format!("https://cdn.example/{}.jpg", ix % 3));
        }
        let covers = covers_with_lead(&tracks, Some("https://cdn.example/portrait.jpg"));
        assert_eq!(covers[0], "https://cdn.example/portrait.jpg");
        assert_eq!(covers.len(), 4, "the portrait and the three different covers");
        let mut sorted = covers.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), covers.len());
        // A portrait that is also a cover is listed once; no portrait leaves the covers alone.
        assert_eq!(covers_with_lead(&tracks, Some("https://cdn.example/1.jpg")).len(), 3);
        assert_eq!(covers_with_lead(&tracks, None)[0], "https://cdn.example/0.jpg");
        assert!(covers_with_lead(&[], Some("")).is_empty());
    }

    #[test]
    fn a_followed_artists_portrait_leads_their_mix() {
        let mut pool: Vec<Track> = (1..=12).map(track).collect();
        for (ix, item) in pool.iter_mut().enumerate() {
            let group = (ix % 3) as u128 + 1;
            item.artist = ArtistRef::new(Uuid::from_u128(100 + group), format!("Artista {group}"));
            item.cover_url = Some(format!("https://cdn.example/{group}.jpg"));
        }
        let followed: Vec<FollowedArtist> = (1..=3u128)
            .map(|group| FollowedArtist {
                id: Uuid::from_u128(100 + group),
                name: format!("Artista {group}"),
                cover_url: Some(format!("https://cdn.example/portrait-{group}.jpg")),
            })
            .collect();
        let mixes = build_personal_mixes_from(&[], &[], &[], &followed, &pool, 7);
        let artist_mix = mixes.iter().find(|m| m.kind == MixKind::Artist).expect("an artist mix");
        assert!(artist_mix.covers[0].contains("portrait-"), "{:?}", artist_mix.covers);
        let night = mixes.iter().find(|m| m.kind == MixKind::Night).expect("a night mix");
        assert!(!night.covers.iter().any(|c| c.contains("portrait-")));
    }

    #[test]
    fn excluded_tracks_and_playlists_never_appear_in_personal_mixes() {
        let mut pool: Vec<Track> = (1..=16).map(track).collect();
        for (ix, item) in pool.iter_mut().enumerate() {
            let group = (ix % 4) as u128 + 1;
            item.artist = ArtistRef::new(Uuid::from_u128(100 + group), format!("Artista {group}"));
            item.duration_ms = 180_000;
        }
        let excluded_track = pool[0].clone();
        let playlist_track = pool[1].clone();
        let playlist = crate::config::Playlist::new("Sleep", vec![playlist_track.clone()]);
        let library = LibraryView {
            playlists: vec![playlist.clone()].into(),
            stats: vec![
                PlayStat { track: excluded_track.clone(), plays: 20, last_played: 1_700_000_000 },
                PlayStat { track: playlist_track.clone(), plays: 15, last_played: 1_700_000_000 },
                PlayStat { track: pool[2].clone(), plays: 5, last_played: 1_700_000_000 },
            ]
            .into(),
            liked: vec![excluded_track.clone(), pool[3].clone()].into(),
            recent: vec![playlist_track.clone(), pool[4].clone()].into(),
            excluded_taste_tracks: vec![excluded_track.id].into(),
            excluded_taste_playlists: vec![playlist.id].into(),
            feed_source: Some(Arc::from(pool)),
            ..LibraryView::default()
        };
        let built = build_personal_mixes(&library, 42);
        assert!(!built.is_empty());
        for mix in &built {
            assert!(
                mix.tracks.iter().all(|t| t.id != excluded_track.id && t.id != playlist_track.id),
                "excluded track found in mix {}",
                mix.id
            );
        }
    }
}
