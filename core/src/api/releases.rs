//! `GET /v1/releases/new`: the backend's own list of new releases (albums, singles and EPs of the last eight
//! weeks), with the followed artists the client passes put first.
//!
//! The shape is read defensively (docs/BACKEND.md, «New releases»): every field but the album's identifier,
//! its title and its artist is optional, unknown fields are ignored, a few alternative names are accepted,
//! and an item that cannot be used (no catalogue UUID, no title, no artist) is skipped alone: one bad item
//! never costs the others. The list is not trusted to say what is new: the feed passes every item through
//! [`crate::novelty`] again ([`crate::feed`]).

use serde_json::Value;
use uuid::Uuid;

use super::models::{ArtistRef, count_of};
use crate::error::AppError;

/// The most followed artists sent in `artists=`: the backend reads no more.
pub const MAX_ARTISTS: usize = 40;
/// The releases asked for at once.
pub const LIMIT: u32 = 50;

/// What a release is, as the backend says (`record_type`).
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
}

/// One release of the list: a catalogue album (a single or an EP is an album too), which opens on its album
/// page and plays with `PlayAlbum`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRelease {
    /// The catalogue album's identifier.
    pub id: Uuid,
    pub title: String,
    /// The main artist, with their fans when the backend sends them.
    pub artist: ArtistRef,
    pub cover_url: Option<String>,
    /// The release date of this edition, as written (`YYYY-MM-DD`).
    pub released_on: Option<String>,
    /// The first publication's date, when the backend knows the edition is a later one.
    pub original_released_on: Option<String>,
    pub record_type: RecordType,
    /// The release's own popularity, when sent (larger is more popular).
    pub popularity: Option<u64>,
    pub track_count: Option<u32>,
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
            // The same album twice keeps the first, where the backend put it.
            if !found.iter().any(|known| known.id == item.id) {
                found.push(item);
            }
        }
        Ok(Self { from, to, items: found })
    }
}

impl NewRelease {
    /// One item, or `None` when it cannot be opened or named: an `id` (or `album_id`) that is not a UUID, no
    /// `title` (or `name`), no artist with a UUID and a name (`artist`, or the first good one of `artists`).
    /// The rest is optional and a wrong type there is read as absent.
    pub fn parse(item: &Value) -> Option<Self> {
        let id = text(item, &["id", "album_id"]).and_then(|id| Uuid::parse_str(&id).ok())?;
        let title = text(item, &["title", "name"])?;
        let mut artist = match item.get("artist") {
            Some(one @ Value::Object(_)) => artist(one),
            _ => None,
        }
        .or_else(|| item.get("artists")?.as_array()?.iter().find_map(artist))?;
        if artist.fans.is_none() {
            artist.fans = number(item, &["fans", "artist_fans"]);
        }
        let record_type = text(item, &["record_type", "type", "kind"])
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
            popularity: number(item, &["popularity", "rank"]),
            track_count: number(item, &["track_count", "nb_tracks", "tracks_count"])
                .and_then(|count| u32::try_from(count).ok()),
        })
    }
}

/// An artist object with a UUID `id` and a `name`, and its `fans` if they are a count.
fn artist(value: &Value) -> Option<ArtistRef> {
    let id = text(value, &["id"]).and_then(|id| Uuid::parse_str(&id).ok())?;
    let name = text(value, &["name"])?;
    Some(ArtistRef { fans: number(value, &["fans"]), ..ArtistRef::new(id, name) })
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

#[cfg(test)]
mod tests {
    use super::*;

    const ALBUM: &str = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";
    const ARTIST: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

    fn parse(json: &str) -> Result<NewReleases, AppError> {
        NewReleases::parse(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn a_complete_item_is_read_whole() {
        let list = parse(&format!(
            r#"{{"from": "2026-10-16", "to": "2026-12-11", "items": [{{
                "id": "{ALBUM}", "title": " Banchi di sabbia ", "record_type": "single",
                "artist": {{"id": "{ARTIST}", "name": "Marea", "fans": 1200345}},
                "cover_url": "https://example.org/c.jpg", "released_on": "2026-12-04",
                "original_released_on": null, "track_count": 1, "popularity": 80
            }}]}}"#
        ))
        .unwrap();
        assert_eq!((list.from.as_deref(), list.to.as_deref()), (Some("2026-10-16"), Some("2026-12-11")));
        let [item] = list.items.as_slice() else { panic!("one item: {list:?}") };
        assert_eq!(item.id.to_string(), ALBUM);
        assert_eq!(item.title, "Banchi di sabbia");
        assert_eq!((item.artist.name.as_str(), item.artist.fans), ("Marea", Some(1_200_345)));
        assert_eq!(item.record_type, RecordType::Single);
        assert_eq!(item.record_type.label(), "Singolo");
        assert_eq!(item.released_on.as_deref(), Some("2026-12-04"));
        assert_eq!(item.original_released_on, None);
        assert_eq!((item.track_count, item.popularity), (Some(1), Some(80)));
        assert_eq!(item.cover_url.as_deref(), Some("https://example.org/c.jpg"));
    }

    #[test]
    fn missing_optional_fields_are_absent_and_the_type_defaults_to_album() {
        let list = parse(&format!(
            r#"{{"items": [{{"id": "{ALBUM}", "title": "Disco", "artist": {{"id": "{ARTIST}", "name": "Marea"}}}}]}}"#
        ))
        .unwrap();
        let item = &list.items[0];
        assert_eq!(item.record_type, RecordType::Album);
        assert!(item.cover_url.is_none() && item.released_on.is_none() && item.artist.fans.is_none());
        assert!(item.track_count.is_none() && item.popularity.is_none());
        assert!(list.from.is_none() && list.to.is_none());
    }

    #[test]
    fn unknown_fields_and_other_spellings_are_read_or_ignored() {
        let list = parse(&format!(
            r#"{{"items": [{{
                "album_id": "{ALBUM}", "name": "Disco", "label": "Indie", "explicit": true, "followed": true,
                "artists": [{{"id": 12, "name": "Senza id"}}, {{"id": "{ARTIST}", "name": "Marea", "x": [1]}}],
                "fans": "5400", "release_date": "2026-12-01", "type": "EP", "nb_tracks": 4.0,
                "cover": "https://example.org/d.jpg", "extra": {{"nested": null}}
            }}], "next_offset": null, "server": "v9"}}"#
        ))
        .unwrap();
        let item = &list.items[0];
        assert_eq!(item.artist.id.to_string(), ARTIST, "the first artist with a UUID");
        assert_eq!(item.artist.fans, Some(5_400), "the item's fans for its artist");
        assert_eq!(item.record_type, RecordType::Ep);
        assert_eq!(item.released_on.as_deref(), Some("2026-12-01"));
        assert_eq!(item.track_count, Some(4));
        assert_eq!(item.cover_url.as_deref(), Some("https://example.org/d.jpg"));
    }

    #[test]
    fn a_broken_item_among_good_ones_is_skipped_alone() {
        let good = |n: u8, title: &str| {
            format!(
                r#"{{"id": "00000000-0000-4000-8000-0000000000{n:02}", "title": "{title}",
                    "artist": {{"id": "{ARTIST}", "name": "Marea", "fans": -3}}, "released_on": 20261204}}"#
            )
        };
        let broken = [
            r#"{"id": "not-a-uuid", "title": "Disco", "artist": {"id": "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d", "name": "M"}}"#,
            r#"{"id": "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e", "title": "", "artist": {"id": "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d", "name": "M"}}"#,
            r#"{"id": "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e", "title": "Senza artista"}"#,
            r#"{"id": 7, "title": 8}"#,
            r#""una stringa""#,
            "null",
        ];
        let json = format!(r#"{{"items": [{}, {}, {}]}}"#, good(1, "Uno"), broken.join(", "), good(2, "Due"));
        let list = parse(&json).unwrap();
        let titles: Vec<&str> = list.items.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["Uno", "Due"]);
        assert!(list.items.iter().all(|item| item.artist.fans.is_none()), "a negative count is unknown");
        assert!(list.items.iter().all(|item| item.released_on.is_none()), "a number is not a date");
    }

    #[test]
    fn the_same_album_twice_keeps_the_first() {
        let item = |title: &str| {
            format!(r#"{{"id": "{ALBUM}", "title": "{title}", "artist": {{"id": "{ARTIST}", "name": "M"}}}}"#)
        };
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
