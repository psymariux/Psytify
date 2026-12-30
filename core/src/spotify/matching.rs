//! Which track of the catalogue is a Spotify track. Same main artist, same title, same version and about
//! the same length; when nothing is that close the answer is none: better a missing track than the wrong
//! one. Pure.

use crate::api::{SourceItem, Track};
use crate::catalog::clean_query;
use crate::search::{fold_diacritics, normalize_text};

/// Further apart than this, two tracks with the same name are different recordings.
const MAX_GAP_MS: u64 = 15_000;
/// Within this the two lengths agree.
const CLOSE_MS: u64 = 3_000;

/// Words that make a recording another one, when only one of the two titles has them.
const VERSIONS: [(&str, &str); 14] = [
    ("live", "live"),
    ("remix", "remix"),
    ("rmx", "remix"),
    ("karaoke", "karaoke"),
    ("tribute", "tribute"),
    ("cover", "cover"),
    ("acoustic", "acoustic"),
    ("acustica", "acoustic"),
    ("unplugged", "acoustic"),
    ("instrumental", "instrumental"),
    ("strumentale", "instrumental"),
    ("demo", "demo"),
    ("nightcore", "sped up"),
    ("slowed", "slowed"),
];

/// Words that mark a qualifier (in brackets or after a dash) as describing the release, not the song.
const RELEASE_WORDS: [&str; 13] = [
    "version",
    "versione",
    "edit",
    "mix",
    "mono",
    "stereo",
    "deluxe",
    "anniversary",
    "bonus",
    "explicit",
    "soundtrack",
    "original",
    "single",
];

fn words(text: &str) -> Vec<String> {
    fold_diacritics(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The versions a title declares, one for each time it does: «Live and Let Die (Live)» has two, so it
/// is not the studio «Live and Let Die».
fn versions(title: &str) -> Vec<&'static str> {
    let words = words(title);
    let mut found: Vec<&'static str> = words
        .iter()
        .filter_map(|word| VERSIONS.iter().find(|(known, _)| known == word).map(|(_, version)| *version))
        .collect();
    for pair in words.windows(2) {
        match (pair[0].as_str(), pair[1].as_str()) {
            ("sped", "up") => found.push("sped up"),
            ("dal", "vivo") => found.push("live"),
            _ => {}
        }
    }
    found.sort_unstable();
    found
}

/// Takes off the brackets of `text`, leaving in place what they hold unless `drop` says so.
fn unbracket(text: &str, drop: &mut impl FnMut(&str) -> bool) -> String {
    let (mut out, mut inside, mut depth) = (String::new(), String::new(), 0u32);
    for c in text.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                out.push(' ');
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let held = std::mem::take(&mut inside);
                    if !drop(&held) {
                        out.push_str(&held);
                    }
                    out.push(' ');
                }
            }
            _ if depth > 0 => inside.push(c),
            _ => out.push(c),
        }
    }
    // A bracket never closed: its words are part of the name.
    out.push_str(&inside);
    out
}

/// Splits `text` on `" - "` only outside parentheses/brackets so qualifiers like
/// `(Radio Edit - feat. Guest)` stay intact for [`unbracket`].
fn split_top_level_dash(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0u32;
    let mut start = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b' ' if depth == 0 && text[i..].starts_with(" - ") => {
                parts.push(&text[start..i]);
                i += 3;
                start = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&text[start..]);
    parts
}

/// `title` without the qualifiers (what is in brackets or follows a spaced dash) that `drop` refuses.
/// The rest stays where it was: «(I Can't Get No) Satisfaction» reads in its own order.
fn title_without(title: &str, mut drop: impl FnMut(&str) -> bool) -> String {
    let title = title.replace(" – ", " - ").replace(" — ", " - ");
    let parts = split_top_level_dash(&title);
    let mut iter = parts.into_iter();
    let mut out = unbracket(iter.next().unwrap_or_default(), &mut drop);
    for part in iter {
        if !drop(part) {
            out.push(' ');
            out.push_str(&unbracket(part, &mut drop));
        }
    }
    out
}

/// The qualifier is about the release or names guests: it is not part of the song's name. A version
/// («Live», «Remix») is not a name either, but it is compared on its own ([`versions`]).
fn is_release(qualifier: &str) -> bool {
    let words = words(qualifier);
    let guests =
        words.first().is_some_and(|w| matches!(w.as_str(), "feat" | "ft" | "featuring" | "with" | "from"));
    guests || words.iter().any(|w| w.starts_with("remaster") || RELEASE_WORDS.contains(&w.as_str()))
}

/// Text as it is compared: no accents, punctuation, spaces or guests. A name made only of symbols
/// («!!!») stays as written.
fn key(text: &str) -> String {
    let normalized = normalize_text(&text.replace('&', " and "));
    if normalized.is_empty() {
        text.trim().to_lowercase()
    } else {
        normalized.chars().filter(|c| !c.is_whitespace()).collect()
    }
}

/// The song's name, without what describes the release, the version, or unbracketed guests.
fn song_key(title: &str) -> String {
    let without = title_without(title, |q| is_release(q) || !versions(q).is_empty());
    key(&crate::search::strip_feat(&without))
}

/// Who made the remix: two remixes of a song are two different tracks.
fn remixer(title: &str) -> String {
    let mut named = String::new();
    title_without(title, |q| {
        if versions(q).contains(&"remix") {
            named.push_str(&words(q).join("").replace("rmx", "remix"));
        }
        false
    });
    named
}

fn artist_key(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    key(lower.strip_prefix("the ").unwrap_or(&lower))
}

/// The same main artist, also when either side writes collaborations («A & B», «A, B»).
fn same_artist(wanted: &str, found: &str) -> bool {
    let parts = |text: &str| -> Vec<String> {
        let mut out = Vec::new();
        let whole = artist_key(text);
        if !whole.is_empty() {
            out.push(whole);
        }
        for part in text.split([',', '&', ';']) {
            let k = artist_key(part);
            if !k.is_empty() && !out.contains(&k) {
                out.push(k);
            }
        }
        out
    };
    let wanted = parts(wanted);
    let found = parts(found);
    !wanted.is_empty() && wanted.iter().any(|w| found.iter().any(|f| f == w))
}

/// What to search the catalogue for: artist and song, keeping the version wanted.
pub fn search_query(wanted: &SourceItem) -> String {
    let name = title_without(&wanted.title, |q| versions(q).is_empty() && is_release(q));
    let query = format!("{} {name}", wanted.artist).split_whitespace().collect::<Vec<_>>().join(" ");
    clean_query(&query).unwrap_or(query)
}

fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
        || ('\u{00C0}'..='\u{024F}').contains(&c)
        || ('\u{1E00}'..='\u{1EFF}').contains(&c)
}

fn has_non_latin_letter(text: &str) -> bool {
    text.chars().any(|c| c.is_alphabetic() && !is_latin_letter(c))
}

/// True when one title uses a non-Latin script (e.g. Japanese/Korean/Chinese/Cyrillic) and the
/// other is Latin (e.g. English/romaji localization on Deezer for a Japanese Spotify track).
fn different_script(a: &str, b: &str) -> bool {
    has_non_latin_letter(a) != has_non_latin_letter(b)
}

/// The catalogue track that is `wanted`, if one is close enough; among several the one with the closest
/// length and title, then the first the search gave. When exact title matching finds nothing and
/// the two titles are in different scripts (e.g. Japanese on Spotify, English/romaji on Deezer),
/// falls back to the same artist, same version, and close duration (<= [`CLOSE_MS`]).
pub fn best<'a>(wanted: &SourceItem, found: &'a [SourceItem]) -> Option<&'a SourceItem> {
    let name = song_key(&wanted.title);
    let version = versions(&wanted.title);
    let gap = |item: &SourceItem| match (wanted.duration_ms, item.duration_ms) {
        (Some(a), Some(b)) => a.abs_diff(b),
        _ => 0,
    };
    if let Some(exact) = found
        .iter()
        .filter(|item| {
            same_artist(&wanted.artist, &item.artist)
                && song_key(&item.title) == name
                && versions(&item.title) == version
                && (!version.contains(&"remix") || remixer(&item.title) == remixer(&wanted.title))
                && gap(item) <= MAX_GAP_MS
        })
        .min_by_key(|item| (gap(item) > CLOSE_MS, key(&item.title) != key(&wanted.title), gap(item)))
    {
        return Some(exact);
    }
    let wanted_ms = wanted.duration_ms?;
    found
        .iter()
        .filter(|item| {
            different_script(&wanted.title, &item.title)
                && same_artist(&wanted.artist, &item.artist)
                && versions(&item.title) == version
                && (!version.contains(&"remix") || remixer(&item.title) == remixer(&wanted.title))
                && item.duration_ms.is_some_and(|ms| ms > 0 && wanted_ms.abs_diff(ms) <= CLOSE_MS)
        })
        .min_by_key(|item| item.duration_ms.map_or(u64::MAX, |ms| wanted_ms.abs_diff(ms)))
}

/// Whether a server catalog track is stored in a 100% lossless format (FLAC or WAV).
pub fn is_lossless(track: &Track) -> bool {
    matches!(track.audio_format.to_ascii_lowercase().as_str(), "flac" | "wav")
}

/// Finds an already-imported official **lossless** track in the server's catalog that matches
/// `wanted`. Lossy tracks (`mp3`, `m4a`, `ogg`, …) and non-official uploads (e.g. Internet Archive
/// `cc-*` rips) are never accepted so Spotify playback always resolves the official lossless
/// studio recording.
pub fn best_track<'a>(wanted: &SourceItem, found: &'a [Track]) -> Option<&'a Track> {
    let name = song_key(&wanted.title);
    let version = versions(&wanted.title);
    let gap = |track: &Track| match wanted.duration_ms {
        Some(a) if track.duration_ms > 0 => a.abs_diff(track.duration_ms),
        _ => 0,
    };
    if let Some(exact) = found
        .iter()
        .filter(|track| {
            is_lossless(track)
                && track.licence.kind == "external"
                && same_artist(&wanted.artist, &track.artist.name)
                && song_key(&track.title) == name
                && versions(&track.title) == version
                && (!version.contains(&"remix") || remixer(&track.title) == remixer(&wanted.title))
                && gap(track) <= MAX_GAP_MS
        })
        .min_by_key(|track| (gap(track) > CLOSE_MS, key(&track.title) != key(&wanted.title), gap(track)))
    {
        return Some(exact);
    }
    let wanted_ms = wanted.duration_ms?;
    found
        .iter()
        .filter(|track| {
            is_lossless(track)
                && track.licence.kind == "external"
                && different_script(&wanted.title, &track.title)
                && same_artist(&wanted.artist, &track.artist.name)
                && versions(&track.title) == version
                && (!version.contains(&"remix") || remixer(&track.title) == remixer(&wanted.title))
                && track.duration_ms > 0
                && wanted_ms.abs_diff(track.duration_ms) <= CLOSE_MS
        })
        .min_by_key(|track| wanted_ms.abs_diff(track.duration_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::SourceKind;

    fn item(id: &str, title: &str, artist: &str, seconds: u64) -> SourceItem {
        SourceItem {
            source: SourceKind::Deezer,
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            duration_ms: Some(seconds * 1000),
            cover_url: None,
        }
    }

    fn found<'a>(title: &str, artist: &str, seconds: u64, in_catalogue: &'a [SourceItem]) -> Option<&'a str> {
        best(&item("s", title, artist, seconds), in_catalogue).map(|item| item.id.as_str())
    }

    #[test]
    fn a_remaster_suffix_does_not_hide_the_song() {
        let catalogue = [item("1", "Bohemian Rhapsody (Remastered 2011)", "Queen", 355)];
        assert_eq!(found("Bohemian Rhapsody - Remastered 2011", "Queen", 354, &catalogue), Some("1"));
        assert_eq!(found("Bohemian Rhapsody", "Queen", 354, &catalogue), Some("1"));
    }

    #[test]
    fn guests_in_the_title_or_beside_the_artist_are_the_same_track() {
        let catalogue = [item("1", "Titolo", "Uno", 200)];
        assert_eq!(found("Titolo (feat. Due)", "Uno", 200, &catalogue), Some("1"));
        assert_eq!(found("Titolo (with Due)", "Uno", 200, &catalogue), Some("1"));
        let together = [item("2", "Titolo (feat. Tre)", "Uno & Due", 200)];
        assert_eq!(found("Titolo", "Uno", 200, &together), Some("2"));
    }

    #[test]
    fn brackets_inside_a_name_leave_its_words_where_they_are() {
        let catalogue = [item("1", "I Can't Get No Satisfaction", "The Rolling Stones", 222)];
        assert_eq!(found("(I Can't Get No) Satisfaction", "The Rolling Stones", 222, &catalogue), Some("1"));
    }

    #[test]
    fn accents_case_and_punctuation_do_not_matter() {
        let catalogue = [item("1", "Citta vuota", "Mina", 180), item("2", "Don't Stop", "The Band", 180)];
        assert_eq!(found("Città Vuota", "MINA", 181, &catalogue), Some("1"));
        assert_eq!(found("Dont stop", "Band", 180, &catalogue), Some("2"));
    }

    #[test]
    fn the_same_title_by_another_artist_is_another_track() {
        let catalogue = [item("1", "Hallelujah", "Jeff Buckley", 413)];
        assert_eq!(found("Hallelujah", "Leonard Cohen", 413, &catalogue), None);
        assert_eq!(found("Hallelujah", "", 413, &catalogue), None);
    }

    #[test]
    fn a_live_recording_and_the_studio_one_are_not_exchanged() {
        let live = [item("1", "Creep (Live)", "Radiohead", 238)];
        assert_eq!(found("Creep", "Radiohead", 238, &live), None);
        let both = [item("1", "Creep (Live)", "Radiohead", 238), item("2", "Creep", "Radiohead", 239)];
        assert_eq!(found("Creep", "Radiohead", 238, &both), Some("2"));
        assert_eq!(found("Creep - Live at the Astoria", "Radiohead", 238, &both), Some("1"));
        let die = [item("3", "Live and Let Die (Live)", "Wings", 190)];
        assert_eq!(found("Live and Let Die", "Wings", 190, &die), None);
    }

    #[test]
    fn karaoke_first_in_the_results_is_passed_over() {
        let catalogue = [
            item("1", "Azzurro (Karaoke Version)", "Adriano Celentano", 220),
            item("2", "Azzurro (Instrumental)", "Adriano Celentano", 220),
            item("3", "Azzurro", "Karaoke Band", 220),
            item("4", "Azzurro", "Adriano Celentano", 222),
        ];
        assert_eq!(found("Azzurro", "Adriano Celentano", 220, &catalogue), Some("4"));
        assert_eq!(found("Azzurro", "Adriano Celentano", 220, &catalogue[..3]), None);
    }

    #[test]
    fn another_length_or_another_part_is_not_guessed() {
        let catalogue = [item("1", "Suite (Part 2)", "A", 200), item("2", "Suite", "A", 400)];
        assert_eq!(found("Suite (Part 1)", "A", 200, &catalogue), None);
        assert_eq!(found("Suite", "A", 200, &catalogue), None);
        let lengths = [item("3", "Suite", "A", 210), item("4", "Suite", "A", 201)];
        assert_eq!(found("Suite", "A", 200, &lengths), Some("4"));
    }

    #[test]
    fn a_remix_is_only_the_one_by_the_same_hand() {
        let catalogue = [item("1", "Song (Tizio Remix)", "A", 200), item("2", "Song", "A", 200)];
        assert_eq!(found("Song - Tizio Remix", "A", 200, &catalogue), Some("1"));
        assert_eq!(found("Song - Caio Remix", "A", 200, &catalogue), None);
        assert_eq!(found("Song", "A", 200, &catalogue), Some("2"));
    }

    #[test]
    fn the_search_asks_for_the_song_and_its_version_without_the_release_notes() {
        let query = |title| search_query(&item("s", title, "Queen", 1));
        assert_eq!(query("Under Pressure - Remastered 2011"), "Queen Under Pressure");
        assert_eq!(query("Love of My Life - Live at Wembley"), "Queen Love of My Life Live at Wembley");
        assert_eq!(query("Titolo (feat. X)"), "Queen Titolo");
        assert!(search_query(&item("s", &"x".repeat(300), "Queen", 1)).chars().count() <= 100);
    }

    #[test]
    fn best_track_accepts_only_lossless_server_matches() {
        use crate::api::models::{ArtistRef, Licence};
        let make = |n: u128, format: &str, artist: &str| Track {
            id: uuid::Uuid::from_u128(n),
            title: "One Kiss".into(),
            track_no: Some(1),
            duration_ms: 214_000,
            audio_format: format.into(),
            downloadable: true,
            has_video: false,
            video_ready: false,
            artist: ArtistRef { id: uuid::Uuid::from_u128(99), name: artist.into(), fans: None },
            album: None,
            licence: Licence { kind: "external".into(), attribution: String::new() },
            created_at: "2026-01-01T00:00:00Z".into(),
            cover_url: None,
            released_on: None,
            original_released_on: None,
            popularity: None,
        };
        let wanted = item("s", "One Kiss", "Calvin Harris & Dua Lipa", 214);
        let lossy = [make(1, "mp3", "Calvin Harris"), make(2, "m4a", "Dua Lipa")];
        assert!(best_track(&wanted, &lossy).is_none(), "lossy tracks must never bypass lossless resolve");

        let mixed = [make(1, "mp3", "Calvin Harris"), make(3, "flac", "Dua Lipa")];
        assert_eq!(best_track(&wanted, &mixed).map(|t| t.id), Some(uuid::Uuid::from_u128(3)));

        // Non-official archive uploads (cc-*) must never hijack an official studio FLAC.
        let mut archive = make(4, "flac", "AC/DC");
        archive.title = "Back In Black".into();
        archive.duration_ms = 255_500;
        archive.licence.kind = "cc-by-nc-nd".into();
        let mut official = make(5, "flac", "AC/DC");
        official.title = "Back In Black".into();
        official.duration_ms = 254_000;
        let acdc = item("sp", "Back In Black", "AC/DC", 255);
        assert!(best_track(&acdc, std::slice::from_ref(&archive)).is_none());
        assert_eq!(best_track(&acdc, &[archive, official]).map(|t| t.id), Some(uuid::Uuid::from_u128(5)));
    }

    #[test]
    fn unbracketed_and_mixed_release_feat_match_the_same_song() {
        let catalogue = [
            item("1", "Get Lucky (Radio Edit - feat. Pharrell Williams and Nile Rodgers)", "Daft Punk", 248),
            item("2", "Titolo", "Uno", 200),
        ];
        assert_eq!(
            found(
                "Get Lucky (Radio Edit) [feat. Pharrell Williams and Nile Rodgers]",
                "Daft Punk",
                248,
                &catalogue
            ),
            Some("1")
        );
        assert_eq!(found("Titolo feat. Due", "Uno", 200, &catalogue), Some("2"));
    }

    #[test]
    fn cross_script_translated_title_matches_only_when_artist_version_and_length_agree() {
        let naruto = [
            item("1", "I Said I'm Naruto", "Toshio Masuda", 98),
            item("2", "Haruka Kanata", "ASIAN KUNG-FU GENERATION", 242),
            item("3", "Blue Bird (Instrumental)", "Ikimonogakari", 215),
            item("4", "Sadness and Sorrow", "Musashi Project", 179),
        ];
        assert_eq!(found("オレがナルトだってばよ！", "Toshio Masuda", 99, &naruto), Some("1"));
        assert_eq!(found("遥か彼方", "ASIAN KUNG-FU GENERATION", 243, &naruto), Some("2"));
        assert_eq!(found("ブルーバード", "Ikimonogakari", 218, &naruto), None, "never match instrumental");
        assert_eq!(found("朝", "MUSASHI PROJECT", 95, &naruto), None, "never match far duration");
        assert_eq!(
            found("Different Song", "Toshio Masuda", 98, &naruto),
            None,
            "never fallback Latin-to-Latin"
        );
    }
}
