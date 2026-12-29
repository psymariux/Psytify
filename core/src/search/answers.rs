//! What a search shows: the server's answer and the official catalogue's, as one.
//!
//! The server answers with anything that shares a word with the query, among the few songs its users have imported; the
//! catalogue answers with what the world listens to, in its own good order. Here a song, an artist or an album is there
//! once (the server's copy, which starts at once, where there is one), what the server only guessed is left out, the
//! karaoke and the piano versions of the song that was asked for stay out of its way ([`Original`]), and the playlists
//! of strangers are kept apart from those an editor looks after.

use std::collections::HashSet;

use super::{Prepared, normalize_text, score_pair, score_track_fields, text_match_score_norm};
use crate::api::{
    AlbumSummary, ArtistSummary, MetaArtist, SearchResults, SourceItem, SourceKind, SourcePlaylist, Track,
};
use crate::editorial;

/// Below this score (all the words of the query, at most a typo in one) a song of the server is not an answer.
const ANSWERS_FROM: u32 = 360;
/// Followers from which an artist is known on their own, without songs that prove it.
const KNOWN_FROM: u64 = 100_000;
/// Followers from which an artist the catalogue suggests is worth a place, though the query does not name them.
const POPULAR_FROM: u64 = 50_000;
/// The first songs of the answer, which say what the query is about.
const EVIDENCE: usize = 5;
/// How many of them have to be an artist's for the query to be about that artist.
const EVIDENCE_LEAST: usize = 2;

/// A song of the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Song {
    /// On the server already: it starts at once.
    Server(Box<Track>),
    /// Of the official catalogue: it arrives when it is played.
    Official(SourceItem),
}

impl Song {
    pub fn title(&self) -> &str {
        match self {
            Self::Server(track) => &track.title,
            Self::Official(item) => &item.title,
        }
    }

    pub fn artist(&self) -> &str {
        match self {
            Self::Server(track) => &track.artist.name,
            Self::Official(item) => &item.artist,
        }
    }
}

/// An artist of the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum FoundArtist {
    Official(MetaArtist),
    Server(ArtistSummary),
}

impl FoundArtist {
    pub fn name(&self) -> &str {
        match self {
            Self::Official(artist) => &artist.name,
            Self::Server(artist) => &artist.name,
        }
    }

    fn fans(&self) -> u64 {
        match self {
            Self::Official(artist) => artist.fans,
            Self::Server(_) => 0,
        }
    }
}

/// An album of the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum FoundAlbum {
    Official(SourcePlaylist),
    Server(AlbumSummary),
}

impl FoundAlbum {
    pub fn title(&self) -> &str {
        match self {
            Self::Official(album) => &album.title,
            Self::Server(album) => &album.title,
        }
    }

    pub fn artist(&self) -> &str {
        match self {
            Self::Official(album) => &album.owner,
            Self::Server(album) => &album.artist.name,
        }
    }
}

/// The one thing the query most likely asks for: its place in [`Answers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Best {
    Song(usize),
    Artist(usize),
    Album(usize),
    /// Of [`Answers::editorial`].
    Playlist(usize),
}

/// The answers to a query, in order.
#[derive(Clone, Debug, Default)]
pub struct Answers {
    pub songs: Vec<Song>,
    pub artists: Vec<FoundArtist>,
    pub albums: Vec<FoundAlbum>,
    /// The playlists an editor keeps.
    pub editorial: Vec<SourcePlaylist>,
    /// The playlists of other listeners, for who asks for playlists.
    pub shared: Vec<SourcePlaylist>,
    pub best: Option<Best>,
}

/// What the official catalogue answered.
#[derive(Clone, Copy, Debug, Default)]
pub struct Official<'a> {
    pub songs: &'a [SourceItem],
    pub artists: &'a [MetaArtist],
    /// Albums and playlists.
    pub lists: &'a [SourcePlaylist],
}

/// Whether the query is exactly this title, or this title with its artist, in either order.
fn is_exact(query: &Prepared, artist: &str, title: &str) -> bool {
    let (artist, title) = (normalize_text(artist), normalize_text(title));
    if let Some((asked_artist, asked_title)) = &query.split
        && *asked_artist == artist
        && *asked_title == title
    {
        return true;
    }
    let same = |a: &str, b: &str| {
        query.norm.strip_prefix(a).and_then(|rest| rest.strip_prefix(' ')).is_some_and(|rest| rest == b)
    };
    query.norm == title || same(&artist, &title) || same(&title, &artist)
}

/// Whether the query is this name, whole, give or take a typo or its last letters.
fn is_name(query: &Prepared, name: &str) -> bool {
    let name = normalize_text(name);
    query.norm.split(' ').count() == name.split(' ').count() && text_match_score_norm(&query.norm, &name) > 0
}

/// Whether a playlist's owner is an editor of the catalogue or of a record company, not a listener.
fn is_editor(owner: &str) -> bool {
    const HOUSES: [&str; 5] = ["filtr", "topsify", "digster", "deezer", "editor"];
    let owner = owner.to_lowercase();
    HOUSES.iter().any(|house| owner.contains(house))
}

fn is_nobody(owner: &str) -> bool {
    let owner = owner.trim();
    owner.is_empty() || owner.eq_ignore_ascii_case("anonymous")
}

/// The key under which two copies of a song, or of an album, are the same.
fn key(artist: &str, title: &str) -> (String, String) {
    (normalize_text(artist), normalize_text(title))
}

/// What gives an imitation away, in its title or in who made it. Not every cover: those are songs like the others.
const IMITATIONS: [&str; 22] = [
    "originally performed",
    "karaoke",
    "tribute",
    "in the style of",
    "made famous by",
    "lower key",
    "higher key",
    "backing track",
    "backing version",
    "instrumental version",
    "piano version",
    "cover version",
    "music box",
    "lullaby",
    "for babies",
    "slowed",
    "sped up",
    "speed up",
    "nightcore",
    "8d audio",
    "ringtone",
    "sing2",
];

/// The words of a song that give it away.
fn imitation_words(artist: &str, title: &str) -> impl Iterator<Item = &'static str> {
    let (artist, title) = (normalize_text(artist), normalize_text(title));
    IMITATIONS.into_iter().filter(move |word| artist.contains(word) || title.contains(word))
}

/// The song the query is about, to tell its imitations: the catalogue is full of them, and they carry its words.
struct Original {
    artist: String,
    /// Without what is in brackets.
    title: String,
    /// The query names the artist: a song of the same name by somebody else is not the one.
    named: bool,
}

/// A title without what is in brackets («Time (2023 Remaster)» is «time»). Pure.
fn bare(title: &str) -> String {
    let end = title.find(['(', '[']).filter(|at| *at > 0).unwrap_or(title.len());
    normalize_text(&title[..end])
}

impl Original {
    fn of(query: &Prepared, songs: &[Song]) -> Option<Self> {
        let song = songs.iter().find(|song| !Self::gives_itself_away(query, song.artist(), song.title()))?;
        let artist = normalize_text(song.artist());
        let named = !artist.is_empty() && format!(" {} ", query.norm).contains(&format!(" {artist} "));
        Some(Self { title: bare(song.title()), named, artist })
    }

    /// Its own words say it is an imitation, and the query did not ask for one.
    fn gives_itself_away(query: &Prepared, artist: &str, title: &str) -> bool {
        let mut words = imitation_words(artist, title).peekable();
        words.peek().is_some() && !words.any(|word| query.norm.contains(word))
    }

    /// Whether this, by somebody else, is an imitation of the song. `single`: it is a record with that song alone.
    fn is_imitated_by(&self, query: &Prepared, artist: &str, title: &str, single: bool) -> bool {
        if normalize_text(artist) == self.artist
            || imitation_words(artist, title).any(|word| query.norm.contains(word))
        {
            return false;
        }
        let whole = normalize_text(title);
        Self::gives_itself_away(query, artist, title)
            // «Billie Eilish - Birds of a Feather» by a piano.
            || (whole.contains(&self.artist) && whole.contains(&self.title))
            || ((self.named || single) && bare(title) == self.title)
    }
}

impl Answers {
    /// The answers to `query`. Pure.
    pub fn of(query: &str, server: Option<&SearchResults>, official: Official<'_>) -> Self {
        let query = Prepared::new(query);
        if query.norm.is_empty() {
            return Self::default();
        }
        let mut songs = songs(&query, server.map_or(&[][..], |found| &found.tracks), official.songs);
        let original = Original::of(&query, &songs);
        if let Some(original) = &original {
            songs.retain(|song| !original.is_imitated_by(&query, song.artist(), song.title(), false));
        }
        let artists =
            artists(&query, server.map_or(&[][..], |found| &found.artists), official.artists, &songs);
        let mut albums =
            albums(&query, server.map_or(&[][..], |found| &found.albums), official.lists, &songs);
        if let Some(original) = &original {
            albums.retain(|album| {
                let single = matches!(album, FoundAlbum::Official(sheet) if sheet.kind != "album");
                !original.is_imitated_by(&query, album.artist(), album.title(), single)
            });
        }
        let (editorial, shared) = playlists(&query.norm, official.lists);
        let best = best(&query, &songs, &artists, &albums, &editorial);
        Self { songs, artists, albums, editorial, shared, best }
    }

    /// Nothing at all was found.
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
            && self.artists.is_empty()
            && self.albums.is_empty()
            && self.editorial.is_empty()
            && self.shared.is_empty()
    }
}

/// The catalogue's songs, those the query names first, each as the server's copy where there is one; then the other songs
/// of the server that answer.
fn songs(query: &Prepared, server: &[Track], official: &[SourceItem]) -> Vec<Song> {
    let mut seen = HashSet::new();
    let mut found: Vec<Song> = Vec::with_capacity(official.len() + server.len());
    for item in official {
        let key = key(&item.artist, &item.title);
        if seen.contains(&key) {
            continue;
        }
        let copy =
            server.iter().filter(|track| self::key(&track.artist.name, &track.title) == key).min_by_key(
                |track| (track.licence.kind != "external", !crate::spotify::matching::is_lossless(track)),
            );
        found.push(
            copy.map_or_else(|| Song::Official(item.clone()), |track| Song::Server(Box::new(track.clone()))),
        );
        seen.insert(key);
    }
    // Asked by the artist's name, theirs come before those where they are a guest; asked by title, that title: the song as
    // it is, then its versions and those of others as the catalogue has them, the most heard first.
    let theirs = |song: &Song| normalize_text(song.artist()) == query.norm;
    let plain = |song: &Song| is_exact(query, song.artist(), song.title());
    let version = |song: &Song| plain(song) || is_exact(query, song.artist(), &bare(song.title()));
    // One song by somebody called «Bohemian Rhapsody» does not make it an artist's name.
    let by_artist = match found.iter().filter(|song| theirs(song)).count() {
        0 => false,
        n => n >= EVIDENCE_LEAST || !found.iter().any(version),
    };
    let first = found.iter().find(|song| version(song)).map(|song| normalize_text(song.artist()));
    found.sort_by_key(|song| match (by_artist, version(song)) {
        (true, _) => usize::from(!theirs(song)),
        (false, true) if plain(song) && Some(normalize_text(song.artist())) == first => 0,
        (false, true) => 1,
        (false, false) => 2,
    });
    for track in server {
        if score_track_fields(query, track) >= ANSWERS_FROM
            && seen.insert(key(&track.artist.name, &track.title))
        {
            found.push(Song::Server(Box::new(track.clone())));
        }
    }
    found
}

/// How many of the first songs are this artist's (`name` normalised).
fn evidence(songs: &[Song], name: &str) -> usize {
    songs.iter().take(EVIDENCE).filter(|song| normalize_text(song.artist()) == name).count()
}

/// The artist the query names: known by their followers or by the songs that came with them.
fn asked_artist(query: &Prepared, artists: &[FoundArtist], songs: &[Song]) -> Option<usize> {
    let proven = |artist: &FoundArtist| evidence(songs, &normalize_text(artist.name())) >= EVIDENCE_LEAST;
    artists
        .iter()
        .position(|artist| {
            normalize_text(artist.name()) == query.norm && (artist.fans() >= KNOWN_FROM || proven(artist))
        })
        .or_else(|| artists.iter().position(|artist| is_name(query, artist.name()) && proven(artist)))
}

fn artists(
    query: &Prepared,
    server: &[ArtistSummary],
    official: &[MetaArtist],
    songs: &[Song],
) -> Vec<FoundArtist> {
    let singers: HashSet<String> = songs.iter().map(|song| normalize_text(song.artist())).collect();
    // The same name twice is the known one and a stray page.
    let mut found: Vec<FoundArtist> = Vec::with_capacity(official.len());
    for artist in official {
        let name = normalize_text(&artist.name);
        if !(artist.fans >= POPULAR_FROM || singers.contains(&name) || query.score(&artist.name) > 0) {
            continue;
        }
        match found.iter_mut().find(|known| normalize_text(known.name()) == name) {
            Some(known) if known.fans() < artist.fans => *known = FoundArtist::Official(artist.clone()),
            Some(_) => {}
            None => found.push(FoundArtist::Official(artist.clone())),
        }
    }
    for artist in server {
        let name = normalize_text(&artist.name);
        if query.score(&artist.name) >= ANSWERS_FROM
            && !found.iter().any(|known| normalize_text(known.name()) == name)
        {
            found.push(FoundArtist::Server(artist.clone()));
        }
    }
    let asked = asked_artist(query, &found, songs).map(|ix| normalize_text(found[ix].name()));
    let first = songs.first().map(|song| normalize_text(song.artist()));
    found.sort_by_key(|artist| {
        let name = Some(normalize_text(artist.name()));
        if name == asked {
            0
        } else if name == first {
            1
        } else if artist.fans() >= POPULAR_FROM {
            2
        } else {
            3
        }
    });
    found
}

fn albums(
    query: &Prepared,
    server: &[AlbumSummary],
    lists: &[SourcePlaylist],
    songs: &[Song],
) -> Vec<FoundAlbum> {
    let mut seen = HashSet::new();
    let mut found: Vec<FoundAlbum> = lists
        .iter()
        .filter(|list| list.kind != "playlist" && seen.insert(key(&list.owner, &list.title)))
        .map(|list| FoundAlbum::Official(list.clone()))
        .collect();
    // A query that names a song or an artist is about them: the other albums only share a word with it. One that names
    // nothing («rock») keeps the catalogue's own order.
    let first = songs.first().map(|song| normalize_text(song.artist()));
    let about =
        songs.first().is_some_and(|song| score_pair(query, song.artist(), song.title()) >= ANSWERS_FROM);
    if about {
        let rank = |album: &FoundAlbum| {
            let theirs = Some(normalize_text(album.artist())) == first;
            let exact = is_exact(query, album.artist(), album.title());
            match (theirs, exact) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            }
        };
        found.retain(|album| rank(album) < 3 || score_pair(query, album.artist(), album.title()) > 0);
        found.sort_by_key(rank);
    }
    for album in server {
        if score_pair(query, &album.artist.name, &album.title) >= ANSWERS_FROM
            && seen.insert(key(&album.artist.name, &album.title))
        {
            found.push(FoundAlbum::Server(album.clone()));
        }
    }
    found
}

/// The playlists: an editor's (those of the Home first, when the query is their name) and the other listeners'.
fn playlists(query: &str, lists: &[SourcePlaylist]) -> (Vec<SourcePlaylist>, Vec<SourcePlaylist>) {
    let mut editorial = editorial::named(query);
    let mut shared: Vec<SourcePlaylist> = Vec::new();
    for list in lists.iter().filter(|list| {
        list.kind == "playlist" && matches!(list.source, SourceKind::Deezer | SourceKind::Spotify)
    }) {
        if editorial.iter().any(|known| known.id == list.id) {
            continue;
        }
        if is_editor(&list.owner) {
            editorial.push(list.clone());
        } else if !is_nobody(&list.owner)
            && !shared.iter().any(|known| {
                known.owner == list.owner && normalize_text(&known.title) == normalize_text(&list.title)
            })
        {
            shared.push(list.clone());
        }
    }
    // An editor's playlist the query does not name is there by chance.
    editorial.retain(|list| text_match_score_norm(query, &normalize_text(&list.title)) > 0);
    (editorial, shared)
}

fn best(
    query: &Prepared,
    songs: &[Song],
    artists: &[FoundArtist],
    albums: &[FoundAlbum],
    editorial: &[SourcePlaylist],
) -> Option<Best> {
    // «rock», «anni 80»: the word is a playlist's whole name.
    if editorial.first().is_some_and(|list| editorial::is_name(&query.norm, &list.title)) {
        return Some(Best::Playlist(0));
    }
    if let Some(ix) = asked_artist(query, artists, songs) {
        return Some(Best::Artist(ix));
    }
    let song = songs.first().map(|song| {
        (is_exact(query, song.artist(), song.title()), score_pair(query, song.artist(), song.title()))
    });
    let album = albums.iter().position(|album| is_exact(query, album.artist(), album.title()));
    match (song, album) {
        (Some((true, _)), _) => return Some(Best::Song(0)),
        (_, Some(ix)) => return Some(Best::Album(ix)),
        (Some((false, score)), None) if score > 0 => return Some(Best::Song(0)),
        _ => {}
    }
    if let Some(ix) = artists.iter().position(|artist| is_name(query, artist.name())) {
        return Some(Best::Artist(ix));
    }
    // Words that are nobody's name or title («musica per studiare»): the songs, and no card that pretends to know.
    albums
        .iter()
        .position(|album| score_pair(query, album.artist(), album.title()) >= ANSWERS_FROM)
        .map(Best::Album)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures;

    fn official(id: u64, title: &str, artist: &str) -> SourceItem {
        SourceItem {
            source: SourceKind::Deezer,
            id: id.to_string(),
            title: title.into(),
            artist: artist.into(),
            duration_ms: Some(200_000),
            cover_url: None,
        }
    }

    fn artist(id: u64, name: &str, fans: u64) -> MetaArtist {
        MetaArtist { id, name: name.into(), image_url: None, fans }
    }

    fn list(id: u64, kind: &str, title: &str, owner: &str) -> SourcePlaylist {
        SourcePlaylist {
            source: SourceKind::Deezer,
            id: format!("{}/{id}", if kind == "playlist" { "playlist" } else { "album" }),
            title: title.into(),
            owner: owner.into(),
            cover_url: None,
            kind: kind.into(),
            released_on: None,
        }
    }

    /// The catalogue's real answers, shortened.
    #[test]
    fn imitations_stay_out_of_the_way_of_the_song_they_imitate() {
        let songs = [
            official(1, "BIRDS OF A FEATHER", "Billie Eilish"),
            official(2, "Billie Eilish - BIRDS OF A FEATHER (Piano Version)", "Capybara Piano"),
            official(3, "Birds Of A Feather (Originally Performed by Billie Eilish)", "Vox Freaks"),
            official(4, "BIRDS OF A FEATHER", "Midnite String Quartet"),
            official(5, "BIRDS OF A FEATHER (Lower Key)", "Sing2Guitar"),
            official(6, "BIRDS OF A FEATHER (ISOLATED VOCALS)", "Billie Eilish"),
        ];
        let lists = [
            list(1, "single", "BIRDS OF A FEATHER", "George White Group"),
            list(2, "single", "BIRDS OF A FEATHER (Originally Performed by Billie Eilish)", "karaoke SESH"),
            list(3, "album", "HIT ME HARD AND SOFT", "Billie Eilish"),
        ];
        let of =
            |query: &str| Answers::of(query, None, Official { songs: &songs, artists: &[], lists: &lists });
        let by = |answers: &Answers| answers.songs.iter().map(|s| s.artist().to_owned()).collect::<Vec<_>>();

        let asked = of("Billie Eilish Birds of a Feather");
        assert_eq!(by(&asked), ["Billie Eilish", "Billie Eilish"], "hers, both versions, and nobody else's");
        assert!(asked.albums.iter().all(|album| album.artist() == "Billie Eilish"), "{:?}", asked.albums);
        // Without her name a real cover is a song like the others; the imitations and their singles are not.
        let title = of("birds of a feather");
        assert_eq!(by(&title), ["Billie Eilish", "Midnite String Quartet", "Billie Eilish"]);
        assert_eq!(title.songs[0].title(), "BIRDS OF A FEATHER", "the song as it is");
        assert!(title.albums.iter().all(|album| album.artist() == "Billie Eilish"), "{:?}", title.albums);
        // Who looks for one finds it.
        assert!(by(&of("birds of a feather piano version")).contains(&"Capybara Piano".to_owned()));
        assert!(by(&of("birds of a feather lower key")).contains(&"Sing2Guitar".to_owned()));
    }

    #[test]
    fn the_song_as_it_is_comes_first_then_its_versions_as_the_catalogue_has_them() {
        let songs = [
            official(1, "Bohemian Rhapsody (Live Aid)", "Queen"),
            official(2, "Bohemian Rhapsody", "Queen"),
            official(3, "Bohemian Rhapsody", "The Braids"),
            official(4, "Don't Stop Me Now", "Bohemian Rhapsody"),
            official(5, "Bohemian Rhapsody (Live)", "Queen"),
        ];
        let found =
            Answers::of("bohemian rhapsody", None, Official { songs: &songs, artists: &[], lists: &[] });
        let ids: Vec<&str> = found
            .songs
            .iter()
            .map(|song| if let Song::Official(item) = song { item.id.as_str() } else { "" })
            .collect();
        assert_eq!(ids, ["2", "1", "3", "5", "4"]);
    }

    #[test]
    fn an_album_with_the_name_of_somebody_elses_song_stays() {
        let songs = [official(1, "Discovery", "Sconosciuto"), official(2, "One More Time", "Daft Punk")];
        let lists = [list(1, "album", "Discovery", "Daft Punk")];
        let found = Answers::of("discovery", None, Official { songs: &songs, artists: &[], lists: &lists });
        assert_eq!(found.albums.len(), 1);
        // A word in common is no imitation.
        let songs =
            [official(1, "Bohemian Rhapsody", "Queen"), official(2, "Caribbean Queen", "Billy Ocean")];
        let found = Answers::of("queen", None, Official { songs: &songs, artists: &[], lists: &[] });
        assert_eq!(found.songs.len(), 2);
        assert_eq!(
            (bare("Time (2023 Remaster)"), bare("(Everything I Do)")),
            ("time".into(), "everything i do".into())
        );
    }

    fn track(n: u128, title: &str, artist: &str) -> Track {
        let mut track = fixtures::track(n);
        track.title = title.into();
        track.artist.name = artist.into();
        track.album = None;
        track
    }

    fn server(tracks: Vec<Track>) -> SearchResults {
        SearchResults { tracks, ..SearchResults::default() }
    }

    fn titles(answers: &Answers) -> Vec<&str> {
        answers.songs.iter().map(Song::title).collect()
    }

    #[test]
    fn what_the_server_only_guesses_is_left_out() {
        // «Pink Floyd Time» on the server gives songs with «time» in them, and artists with nothing to do with it.
        let found = server(vec![
            track(1, "This Is My Time", "Gary Barlow"),
            track(2, "Waka Waka (This Time for Africa)", "Shakira"),
            track(3, "Time", "Pink Floyd"),
        ]);
        let songs = [official(1, "Time", "Pink Floyd"), official(2, "Time (2023 Remaster)", "Pink Floyd")];
        let artists = [artist(1, "The Australian Pink Floyd Show", 22_373), artist(2, "Guy Pratt", 471)];
        let lists =
            [list(1, "album", "Meddle", "Pink Floyd"), list(2, "album", "On the other side", "House")];
        let answers = Answers::of(
            "Pink Floyd Time",
            Some(&found),
            Official { songs: &songs, artists: &artists, lists: &lists },
        );
        assert_eq!(titles(&answers), ["Time", "Time (2023 Remaster)"]);
        assert!(
            matches!(&answers.songs[0], Song::Server(track) if track.artist.name == "Pink Floyd"),
            "its copy"
        );
        assert!(answers.artists.is_empty(), "tribute bands are not who was asked for");
        assert_eq!(answers.albums.iter().map(FoundAlbum::title).collect::<Vec<_>>(), ["Meddle"]);
        assert_eq!(answers.best, Some(Best::Song(0)));
    }

    #[test]
    fn an_artist_is_the_best_answer_only_when_the_songs_agree() {
        let queen = artist(1, "Queen", 12_932_398);
        let songs = [
            official(1, "Bohemian Rhapsody", "Queen"),
            official(2, "Don't Stop Me Now", "Queen"),
            official(3, "Under Pressure", "Queen"),
        ];
        let by_name = Answers::of(
            "queen",
            None,
            Official { songs: &songs, artists: std::slice::from_ref(&queen), lists: &[] },
        );
        assert_eq!(by_name.best, Some(Best::Artist(0)));

        // Somebody is called like the song: the song is what the world means.
        let namesake = [artist(2, "Bohemian Rhapsody", 5_384), queen];
        let by_title = Answers::of(
            "bohemian rhapsody",
            None,
            Official { songs: &songs, artists: &namesake, lists: &[] },
        );
        assert_eq!(by_title.best, Some(Best::Song(0)));
        assert_eq!(by_title.artists[0].name(), "Queen", "the singer of the song comes first");
    }

    #[test]
    fn a_name_with_a_typo_or_still_being_typed_finds_its_artist() {
        let songs = [official(1, "Emozioni", "Lucio Battisti"), official(2, "Ancora tu", "Lucio Battisti")];
        let artists = [artist(1, "Lucio Battisti", 161_185), artist(2, "Lucio Dalla", 133_137)];
        for query in ["lucio batisti", "lucio batt", "LUCIO BATTISTI"] {
            let answers = Answers::of(query, None, Official { songs: &songs, artists: &artists, lists: &[] });
            assert_eq!(answers.best, Some(Best::Artist(0)), "{query}");
        }
    }

    #[test]
    fn asked_by_name_an_artists_own_songs_come_before_those_with_a_guest() {
        let songs = [
            official(1, "Soldi famiglia", "SCH"),
            official(2, "Purosangue", "Sfera Ebbasta"),
            official(3, "Victory Lap", "Sfera Ebbasta"),
        ];
        let artists = [artist(1, "Sfera Ebbasta", 3), artist(2, "Sfera Ebbasta", 202_834)];
        let answers =
            Answers::of("sfera ebbasta", None, Official { songs: &songs, artists: &artists, lists: &[] });
        assert_eq!(titles(&answers), ["Purosangue", "Victory Lap", "Soldi famiglia"]);
        assert_eq!(answers.artists.len(), 1, "one page of the two");
        assert!(matches!(&answers.artists[0], FoundArtist::Official(artist) if artist.id == 2));
    }

    #[test]
    fn a_strangers_playlist_is_never_the_best_answer() {
        let lists = [
            list(1, "playlist", "Pop Italiano", "Thikow"),
            list(2, "playlist", "Pop Italiano", "anonymous"),
            list(3, "playlist", "pop italiano", "Thikow"),
            list(4, "playlist", "100% Luis Miguel", "Deezer Artist Editor"),
        ];
        let songs = [official(1, "Vivo", "Levante")];
        let answers =
            Answers::of("Pop italiano", None, Official { songs: &songs, artists: &[], lists: &lists });
        assert_eq!(answers.shared.len(), 1, "no nameless owners, no copies");
        assert_eq!(answers.editorial.len(), 1, "the editors' one with this name, not one found by chance");
        assert_eq!(answers.editorial[0].owner, "Filtr Italy");
        assert_eq!(answers.best, Some(Best::Playlist(0)));

        let nobody =
            Answers::of("musica per studiare", None, Official { songs: &songs, artists: &[], lists: &[] });
        assert_eq!(nobody.best, None, "no card for words that are nobody's name");
        assert_eq!(nobody.songs.len(), 1);
    }

    #[test]
    fn an_album_is_the_best_answer_when_no_song_has_its_name() {
        let songs = [official(1, "Time", "Pink Floyd"), official(2, "Money", "Pink Floyd")];
        let lists = [
            list(1, "album", "Dub Side of the Moon", "Easy Star All-Stars"),
            list(2, "album", "The Dark Side of the Moon", "Pink Floyd"),
        ];
        let answers = Answers::of(
            "the dark side of the moon",
            None,
            Official { songs: &songs, artists: &[], lists: &lists },
        );
        let Some(Best::Album(ix)) = answers.best else { panic!("{:?}", answers.best) };
        assert_eq!(answers.albums[ix].artist(), "Pink Floyd");
    }

    #[test]
    fn a_genre_keeps_the_catalogues_own_order() {
        let songs = [official(1, "Creep", "Radiohead"), official(2, "Rocket Man", "Elton John")];
        let artists = [artist(1, "Coldplay", 18_530_874), artist(2, "Rock Band Tribute", 12)];
        let lists = [list(1, "album", "AM", "Arctic Monkeys"), list(2, "album", "Fallen", "Evanescence")];
        let answers = Answers::of("rock", None, Official { songs: &songs, artists: &artists, lists: &lists });
        assert_eq!(titles(&answers), ["Creep", "Rocket Man"]);
        assert_eq!(answers.albums.len(), 2);
        assert_eq!(answers.artists[0].name(), "Coldplay");
        assert_eq!(answers.best, Some(Best::Playlist(0)), "the rock editors' playlist");
    }

    #[test]
    fn without_the_catalogue_the_server_answers_alone() {
        let found = server(vec![track(1, "Time (You and I)", "Khruangbin"), track(2, "Other", "Someone")]);
        let answers = Answers::of("time", Some(&found), Official::default());
        assert_eq!(titles(&answers), ["Time (You and I)"]);
        assert_eq!(answers.best, Some(Best::Song(0)));
        assert!(Answers::of("  ", Some(&found), Official::default()).is_empty());
    }

    #[test]
    fn official_lossless_server_copy_beats_archive_rip_and_lossy_copy() {
        let mut archive = track(1, "Back In Black", "AC/DC");
        archive.licence.kind = "cc-by-nc-nd".into();
        archive.audio_format = "flac".into();

        let mut lossy = track(2, "Back In Black", "AC/DC");
        lossy.licence.kind = "external".into();
        lossy.audio_format = "m4a".into();

        let mut official_flac = track(3, "Back In Black", "AC/DC");
        official_flac.licence.kind = "external".into();
        official_flac.audio_format = "flac".into();

        let found = server(vec![archive, lossy, official_flac.clone()]);
        let songs = [official(10, "Back In Black", "AC/DC")];
        let answers = Answers::of(
            "AC/DC Back In Black",
            Some(&found),
            Official { songs: &songs, artists: &[], lists: &[] },
        );
        assert!(matches!(&answers.songs[0], Song::Server(t) if t.id == official_flac.id));
    }
}
