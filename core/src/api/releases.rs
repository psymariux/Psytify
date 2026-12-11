//! `GET /v1/releases/new`: the backend's own list of new releases (albums, singles and EPs of the last eight
//! weeks), with the followed artists the client passes put first.
//!
//! The production server answers with the official catalogue's records: the release's and the artist's `id`
//! are numbers (the catalogue's own ids, not catalogue UUIDs), and such a release opens like an official album
//! of the search (`GET /v1/meta/albums/{id}`) and plays through the same resolve flow. A UUID id (a catalogue
//! album) is accepted too. The shape is read defensively (docs/BACKEND.md, «New releases»): only the id, the
//! title and the artist's name are required, unknown fields are ignored, a field of the wrong type is read as
//! absent, and an item that cannot be used is skipped alone: one bad item never costs the others. The list is
//! not trusted to say what is new: the feed passes every item through [`crate::novelty`] again
//! ([`crate::feed`]).

use std::fmt;

use serde_json::Value;
use uuid::Uuid;

use super::models::{ArtistRef, SourceKind, SourcePlaylist, count_of};
use crate::error::AppError;

/// The most artist ids sent in `artists=`: the backend reads no more.
pub const MAX_ARTISTS: usize = 40;
/// The releases asked for at once.
pub const LIMIT: u32 = 50;

/// What a release is, as the backend says (`kind`, or `record_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordType {
    /// Also a compilation, and what an item without a known type is taken for.
    #[default]
    Album,
    Single,
    Ep,
}

impl RecordType {
    /// `album`, `single`, `ep` (any case); `compile` and `compilation` are albums. Anything else is unknown.
    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "album" | "compile" | "compilation" => Some(Self::Album),
            "single" => Some(Self::Single),
            "ep" => Some(Self::Ep),
            _ => None,
        }
    }

    /// «Album», «Singolo» or «EP», for the text under a title.
    pub fn label(self) -> &'static str {
        match self {
            Self::Album => "Album",
            Self::Single => "Singolo",
            Self::Ep => "EP",
        }
    }

    /// `album`, `single` or `ep`: the official catalogue's word, as a [`SourcePlaylist`] carries it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Album => "album",
            Self::Single => "single",
            Self::Ep => "ep",
        }
    }
}

/// Whose id an item carries: a catalogue UUID, or the official catalogue's number. The two never mix: an
/// official id is kept with its origin and only becomes a (synthetic) UUID through [`ListedId::uuid`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListedId {
    Catalogue(Uuid),
    Official(u64),
}

impl ListedId {
    /// A JSON number or numeric string is an official id; a UUID string is a catalogue id; anything else is
    /// unusable.
    fn parse(value: &Value) -> Option<Self> {
        match value {
            Value::Number(number) => number.as_u64().map(Self::Official),
            Value::String(text) => {
                let text = text.trim();
                if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
                    text.parse().ok().map(Self::Official)
                } else {
                    Uuid::parse_str(text).ok().map(Self::Catalogue)
                }
            }
            _ => None,
        }
    }

    /// The catalogue UUID, or for an official id a synthetic one that names it in the feed and in the
    /// frontends' keys. A synthetic UUID has version 0 and a fixed tag per `what`, so it can never equal a
    /// catalogue id (UUID v4) nor an official id of the other kind.
    pub fn uuid(self, what: Official) -> Uuid {
        match self {
            Self::Catalogue(id) => id,
            Self::Official(number) => Uuid::from_u128((u128::from(what.tag()) << 64) | u128::from(number)),
        }
    }

    /// The official catalogue's number, if that is whose id it is.
    pub fn official(self) -> Option<u64> {
        match self {
            Self::Official(number) => Some(number),
            Self::Catalogue(_) => None,
        }
    }
}

impl fmt::Display for ListedId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalogue(id) => write!(f, "{id}"),
            Self::Official(number) => write!(f, "deezer:{number}"),
        }
    }
}

/// What a synthetic UUID of an official id stands for ([`ListedId::uuid`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Official {
    Album,
    Artist,
}

impl Official {
    /// Whether `id` is a synthetic UUID of this kind ([`ListedId::uuid`]), not a catalogue id.
    pub fn owns(self, id: Uuid) -> bool {
        (id.as_u128() >> 64) as u64 == self.tag()
    }

    /// The high 64 bits: «DEE2E0A1» or «DEE2E0A2», then zeros, which puts 0 in the UUID's version nibble.
    fn tag(self) -> u64 {
        match self {
            Self::Album => 0xDEE2_E0A1_0000_0000,
            Self::Artist => 0xDEE2_E0A2_0000_0000,
        }
    }
}

/// The artist of a listed release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedArtist {
    /// `None` when the item gives no usable id.
    pub id: Option<ListedId>,
    pub name: String,
    /// The artist's fans across the service (`artist_fans`, or `artist.fans`).
    pub fans: Option<u64>,
}

impl ListedArtist {
    /// The artist as the feed names them: the catalogue UUID, or a synthetic one (from the official id, else
    /// from the name, so that the same artist always gets the same).
    pub fn reference(&self) -> ArtistRef {
        let id = match self.id {
            Some(id) => id.uuid(Official::Artist),
            None => ListedId::Official(fnv(&self.name.to_lowercase())).uuid(Official::Artist),
        };
        ArtistRef { fans: self.fans, ..ArtistRef::new(id, self.name.clone()) }
    }
}

/// One release of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRelease {
    pub id: ListedId,
    pub title: String,
    pub artist: ListedArtist,
    pub cover_url: Option<String>,
    /// The release date of this edition, as written (`YYYY-MM-DD`).
    pub released_on: Option<String>,
    /// The first publication's date, when the backend knows the edition is a later one.
    pub original_released_on: Option<String>,
    pub record_type: RecordType,
    /// The release's own fans (`fans`), when sent.
    pub fans: Option<u64>,
    /// The release's popularity (`popularity`, `rank`), when sent.
    pub popularity: Option<u64>,
    /// `null` in the list today: the album page says.
    pub track_count: Option<u32>,
    /// The server says the artist is one of those the client passed in `artists=`.
    pub followed: bool,
}

impl NewRelease {
    /// The official album to open and play, for a release with an official id: the same sheet the search's
    /// official albums open (`GET /v1/meta/albums/{id}`, then the resolve flow to play). `None` for a
    /// catalogue album.
    pub fn official_album(&self) -> Option<SourcePlaylist> {
        let number = self.id.official()?;
        Some(SourcePlaylist {
            source: SourceKind::Deezer,
            id: format!("album/{number}"),
            title: self.title.clone(),
            owner: self.artist.name.clone(),
            cover_url: self.cover_url.clone(),
            kind: self.record_type.word().to_owned(),
            released_on: self.released_on.clone(),
        })
    }

    /// One item, or `None` when it cannot be opened or named: an `id` (or `album_id`) that is neither a number
    /// nor a UUID, no `title` (or `name`), no artist name (`artist`, or the first named one of `artists`). The
    /// rest is optional and a wrong type there is read as absent.
    pub fn parse(item: &Value) -> Option<Self> {
        let id = ["id", "album_id"].iter().find_map(|key| ListedId::parse(item.get(key)?))?;
        let title = text(item, &["title", "name"])?;
        let mut artist = match item.get("artist") {
            Some(one @ Value::Object(_)) => artist(one),
            _ => None,
        }
        .or_else(|| item.get("artists")?.as_array()?.iter().find_map(artist))?;
        if let Some(fans) = number(item, &["artist_fans"]) {
            artist.fans = Some(fans);
        }
        let record_type = text(item, &["kind", "record_type", "type"])
            .and_then(|kind| RecordType::parse(&kind))
            .unwrap_or_default();
        Some(Self {
            id,
            title,
            artist,
            cover_url: text(item, &["cover_url", "cover", "image_url"]),
            released_on: text(item, &["released_on", "release_date"]),
            original_released_on: text(item, &["original_released_on", "original_release_date"]),
            record_type,
            fans: number(item, &["fans"]),
            popularity: number(item, &["popularity", "rank"]),
            track_count: number(item, &["track_count", "nb_tracks", "tracks_count"])
                .and_then(|count| u32::try_from(count).ok()),
            followed: item.get("followed").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// The list as the backend answered it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewReleases {
    /// The window the backend searched (`from`, `to`), as written; only informative.
    pub from: Option<String>,
    pub to: Option<String>,
    /// In the backend's order, the unusable items already left out.
    pub items: Vec<NewRelease>,
}

impl NewReleases {
    /// Reads the body of `GET /v1/releases/new`. The envelope must be an object with an `items` array (a bare
    /// array is accepted too); anything else is [`AppError::InvalidResponse`]. Inside it, each item stands
    /// alone ([`NewRelease::parse`]).
    pub fn parse(body: &Value) -> Result<Self, AppError> {
        let (items, from, to) = match body {
            Value::Array(items) => (items, None, None),
            Value::Object(map) => match map.get("items") {
                Some(Value::Array(items)) => (items, text(body, &["from"]), text(body, &["to"])),
                _ => return Err(AppError::InvalidResponse),
            },
            _ => return Err(AppError::InvalidResponse),
        };
        let mut found: Vec<NewRelease> = Vec::new();
        for item in items.iter().filter_map(NewRelease::parse) {
            // The same release twice keeps the first, where the backend put it.
            if !found.iter().any(|known| known.id == item.id) {
                found.push(item);
            }
        }
        Ok(Self { from, to, items: found })
    }
}

/// An artist object with a `name`, its `id` if usable and its `fans` if they are a count.
fn artist(value: &Value) -> Option<ListedArtist> {
    let name = text(value, &["name"])?;
    let id = value.get("id").and_then(ListedId::parse);
    Some(ListedArtist { id, name, fans: number(value, &["fans"]) })
}

/// The first of `keys` that holds a non-empty string, trimmed.
fn text(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|key| value.get(key)?.as_str())
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The first of `keys` that holds a count.
fn number(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| count_of(value.get(key)?))
}

/// FNV-1a: a stable 64-bit number for a name (the same in every session and build).
fn fnv(text: &str) -> u64 {
    text.bytes()
        .fold(0xCBF2_9CE4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3))
}

/// The production server's answer to `GET /v1/releases/new?limit=3`, as received (the cover addresses
/// shortened by whoever copied it): the fixture of the tests that read the real shape.
#[cfg(any(test, feature = "test-support"))]
pub const PRODUCTION_SAMPLE: &str = r#"{"from":"2026-10-16","to":"2026-12-11","items":[
 {"id":1158800201,"title":"Rien à prouver","artist":{"id":1191615,"name":"Jul"},"cover_url":"https://cdn-images.dzcdn.net/images/cover/…/1000x1000-000000-80-0-0.jpg","released_on":"2026-12-04","kind":"album","track_count":null,"fans":20485,"artist_fans":11471502,"followed":false},
 {"id":1158800301,"title":"Bellissima","artist":{"id":1191615,"name":"Jul"},"cover_url":"…","released_on":"2026-12-03","kind":"single","track_count":null,"fans":108,"artist_fans":11471502,"followed":false}]}"#;

#[cfg(test)]
mod tests {
    use super::*;

    const ALBUM: &str = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";
    const ARTIST: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

    fn parse(json: &str) -> Result<NewReleases, AppError> {
        NewReleases::parse(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn the_production_answer_is_read_whole() {
        let list = parse(PRODUCTION_SAMPLE).unwrap();
        assert_eq!((list.from.as_deref(), list.to.as_deref()), (Some("2026-10-16"), Some("2026-12-11")));
        let [album, single] = list.items.as_slice() else { panic!("two items: {list:?}") };
        assert_eq!(album.id, ListedId::Official(1_158_800_201));
        assert_eq!(album.id.to_string(), "deezer:1158800201");
        assert_eq!(album.title, "Rien à prouver");
        assert_eq!(album.artist.id, Some(ListedId::Official(1_191_615)));
        assert_eq!((album.artist.name.as_str(), album.artist.fans), ("Jul", Some(11_471_502)));
        assert_eq!((album.fans, album.track_count, album.followed), (Some(20_485), None, false));
        assert_eq!(album.record_type, RecordType::Album);
        assert_eq!(album.released_on.as_deref(), Some("2026-12-04"));
        assert!(
            album.cover_url.as_deref().is_some_and(|url| url.starts_with("https://cdn-images.dzcdn.net/"))
        );
        assert_eq!((single.record_type, single.fans), (RecordType::Single, Some(108)));
        let sheet = single.official_album().expect("an official album");
        assert_eq!(
            (sheet.source, sheet.id.as_str(), sheet.kind.as_str()),
            (SourceKind::Deezer, "album/1158800301", "single")
        );
        assert_eq!((sheet.owner.as_str(), sheet.kind_label()), ("Jul", "Singolo"));
    }

    #[test]
    fn an_official_id_never_becomes_a_catalogue_uuid() {
        let album = ListedId::Official(1_158_800_201).uuid(Official::Album);
        let artist = ListedId::Official(1_158_800_201).uuid(Official::Artist);
        assert_ne!(album, artist, "an album and an artist with the same number stay apart");
        assert_eq!(album.get_version_num(), 0, "a catalogue id is a v4 UUID");
        assert_eq!(ListedId::Official(1).uuid(Official::Album), ListedId::Official(1).uuid(Official::Album));
        let catalogue = Uuid::parse_str(ALBUM).unwrap();
        assert_eq!(ListedId::Catalogue(catalogue).uuid(Official::Album), catalogue);
        assert_eq!(ListedId::Catalogue(catalogue).official(), None);
        assert!(
            Official::Album.owns(album) && Official::Artist.owns(artist) && !Official::Artist.owns(album)
        );
        assert!(!Official::Artist.owns(catalogue));
    }

    #[test]
    fn a_catalogue_item_with_uuids_is_read_too_and_has_no_official_album() {
        let list = parse(&format!(
            r#"{{"items": [{{"id": "{ALBUM}", "title": " Disco ", "record_type": "ep",
                "artist": {{"id": "{ARTIST}", "name": "Marea", "fans": 1200}}, "followed": true}}]}}"#
        ))
        .unwrap();
        let item = &list.items[0];
        assert_eq!(item.id, ListedId::Catalogue(Uuid::parse_str(ALBUM).unwrap()));
        assert_eq!(item.title, "Disco");
        assert_eq!((item.record_type, item.followed), (RecordType::Ep, true));
        assert_eq!(item.artist.reference().id.to_string(), ARTIST);
        assert_eq!(item.artist.fans, Some(1_200));
        assert!(item.official_album().is_none());
    }

    #[test]
    fn missing_optional_fields_are_absent_and_the_type_defaults_to_album() {
        let list = parse(r#"{"items": [{"id": 7, "title": "Disco", "artist": {"name": "Marea"}}]}"#).unwrap();
        let item = &list.items[0];
        assert_eq!(item.record_type, RecordType::Album);
        assert!(item.cover_url.is_none() && item.released_on.is_none() && item.artist.fans.is_none());
        assert!(item.track_count.is_none() && item.popularity.is_none() && item.fans.is_none());
        assert!(!item.followed && item.artist.id.is_none());
        // Without an id the artist still gets a stable synthetic one, from the name.
        assert_eq!(item.artist.reference().id, item.artist.reference().id);
        assert_eq!(item.artist.reference().id.get_version_num(), 0);
    }

    #[test]
    fn unknown_fields_and_other_spellings_are_read_or_ignored() {
        let list = parse(
            r#"{"items": [{
                "album_id": "123", "name": "Disco", "label": "Indie", "explicit": true, "followed": "yes",
                "artists": [{"id": 12}, {"id": "45", "name": "Marea", "x": [1]}],
                "artist_fans": "5400", "release_date": "2026-12-01", "type": "EP", "nb_tracks": 4.0,
                "cover": "https://example.org/d.jpg", "extra": {"nested": null}
            }], "next_offset": null, "server": "v9"}"#,
        )
        .unwrap();
        let item = &list.items[0];
        assert_eq!(item.id, ListedId::Official(123), "a numeric string is an official id");
        assert_eq!(item.artist.id, Some(ListedId::Official(45)), "the first artist with a name");
        assert_eq!(item.artist.fans, Some(5_400));
        assert!(!item.followed, "a flag that is not a boolean is false");
        assert_eq!(item.record_type, RecordType::Ep);
        assert_eq!(item.released_on.as_deref(), Some("2026-12-01"));
        assert_eq!(item.track_count, Some(4));
        assert_eq!(item.cover_url.as_deref(), Some("https://example.org/d.jpg"));
    }

    #[test]
    fn a_broken_item_among_good_ones_is_skipped_alone() {
        let good = |n: u8, title: &str| {
            format!(
                r#"{{"id": {n}, "title": "{title}", "artist": {{"id": 9, "name": "Marea"}},
                    "artist_fans": -3, "fans": {{}}, "released_on": 20261204, "track_count": null}}"#
            )
        };
        let broken = [
            r#"{"id": "not-an-id", "title": "Disco", "artist": {"id": 1, "name": "M"}}"#,
            r#"{"id": -4, "title": "Negativo", "artist": {"id": 1, "name": "M"}}"#,
            r#"{"id": 5, "title": "", "artist": {"id": 1, "name": "M"}}"#,
            r#"{"id": 6, "title": "Senza artista"}"#,
            r#"{"id": 7, "title": "Artista senza nome", "artist": {"id": 1}}"#,
            r#"{"id": 7.5, "title": 8}"#,
            r#""una stringa""#,
            "null",
        ];
        let json = format!(r#"{{"items": [{}, {}, {}]}}"#, good(1, "Uno"), broken.join(", "), good(2, "Due"));
        let list = parse(&json).unwrap();
        let titles: Vec<&str> = list.items.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["Uno", "Due"]);
        assert!(list.items.iter().all(|item| item.artist.fans.is_none() && item.fans.is_none()));
        assert!(list.items.iter().all(|item| item.released_on.is_none()), "a number is not a date");
    }

    #[test]
    fn the_same_release_twice_keeps_the_first() {
        let item =
            |title: &str| format!(r#"{{"id": 1158800201, "title": "{title}", "artist": {{"name": "M"}}}}"#);
        let list = parse(&format!(r#"{{"items": [{}, {}]}}"#, item("Primo"), item("Secondo"))).unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].title, "Primo");
    }

    #[test]
    fn an_envelope_without_items_is_invalid_but_an_empty_list_is_fine() {
        assert!(matches!(parse(r#"{"error": "not_found"}"#), Err(AppError::InvalidResponse)));
        assert!(matches!(parse(r#"{"items": {}}"#), Err(AppError::InvalidResponse)));
        assert!(matches!(parse("42"), Err(AppError::InvalidResponse)));
        assert!(parse(r#"{"items": []}"#).unwrap().items.is_empty());
        assert_eq!(parse("[]").unwrap(), NewReleases::default());
    }
}
