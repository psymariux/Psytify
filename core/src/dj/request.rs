//! What the listener asks the DJ in their own words: «rock anni 80 per correre», «qualcosa di calmo per
//! studiare», «Lucio Dalla». The text is read here, on the device, with a small vocabulary (moods, genres,
//! decades, Italian and English): what is left over is looked for as an artist or a song.
//!
//! Nothing is guessed: a text the vocabulary does not know is simply a search.

use std::ops::RangeInclusive;

use super::DjVibe;
use crate::api::Track;
use crate::search::normalize_text;

/// Longest request read, in characters: the rest is ignored.
pub const MAX_REQUEST_CHARS: usize = 120;

/// Words that carry no meaning for the search: how people ask, articles and prepositions.
const FILLER: &[&str] = &[
    "a",
    "about",
    "adesso",
    "al",
    "alla",
    "ancora",
    "ascoltare",
    "artista",
    "bella",
    "belle",
    "brani",
    "brano",
    "by",
    "canzone",
    "canzoni",
    "che",
    "come",
    "con",
    "da",
    "dai",
    "dammi",
    "degli",
    "dei",
    "del",
    "della",
    "delle",
    "di",
    "dj",
    "e",
    "ed",
    "fai",
    "fammi",
    "for",
    "from",
    "gli",
    "hits",
    "i",
    "il",
    "in",
    "la",
    "le",
    "like",
    "lo",
    "me",
    "metti",
    "mettimi",
    "mi",
    "music",
    "musica",
    "musiche",
    "nel",
    "of",
    "ora",
    "per",
    "pezzi",
    "pezzo",
    "piu",
    "play",
    "please",
    "po",
    "puoi",
    "qualche",
    "qualcosa",
    "roba",
    "sentire",
    "sentirmi",
    "simile",
    "simili",
    "some",
    "something",
    "songs",
    "stile",
    "suona",
    "suonami",
    "the",
    "tipo",
    "to",
    "un",
    "una",
    "uno",
    "voglio",
    "vorrei",
];

/// The words at the start of a request that only say «play»: they never belong to a title.
const COMMANDS: &[&str] = &[
    "adesso",
    "ascoltare",
    "dai",
    "dammi",
    "dj",
    "fai",
    "fammi",
    "metti",
    "mettimi",
    "ora",
    "play",
    "puoi",
    "sentire",
    "suona",
    "suonami",
    "voglio",
    "vorrei",
];

const MOODS: &[(DjVibe, &[&str])] = &[
    (
        DjVibe::Energia,
        &[
            "allenamento",
            "allenarmi",
            "ballare",
            "carica",
            "correre",
            "corsa",
            "dance",
            "energia",
            "energica",
            "energico",
            "energy",
            "festa",
            "gym",
            "palestra",
            "party",
            "ritmo",
            "running",
            "workout",
        ],
    ),
    (
        DjVibe::Notturno,
        &[
            "calma",
            "calme",
            "calmo",
            "chill",
            "dormire",
            "malinconica",
            "malinconico",
            "night",
            "notte",
            "notturna",
            "notturno",
            "relax",
            "rilassante",
            "rilassanti",
            "rilassarmi",
            "sad",
            "sera",
            "sleep",
            "tranquilla",
            "tranquillo",
            "triste",
            "tristi",
        ],
    ),
    (DjVibe::Classici, &["classici", "nostalgia", "oldies", "vecchi", "vecchie"]),
    (
        DjVibe::Scoperta,
        &["discover", "new", "novita", "nuova", "nuove", "nuovi", "nuovo", "scoperta", "scoprire"],
    ),
    (
        DjVibe::Focus,
        &["concentrarmi", "concentrazione", "focus", "lavorare", "leggere", "studiare", "studio", "study"],
    ),
];

/// A genre as people write it (normalised, one or two words), how the catalogue calls it, how it is said.
const GENRES: &[(&str, &str, &str)] = &[
    ("hip hop", "hip hop", "hip hop"),
    ("rap italiano", "rap italiano", "rap italiano"),
    ("musica italiana", "italian hits", "musica italiana"),
    ("musica classica", "classical", "musica classica"),
    ("j pop", "j-pop", "J-Pop"),
    ("k pop", "k-pop", "K-Pop"),
    ("lo fi", "lo-fi", "lo-fi"),
    ("r b", "r&b", "R&B"),
    ("rap", "rap", "rap"),
    ("trap", "trap", "trap"),
    ("rock", "rock", "rock"),
    ("metal", "metal", "metal"),
    ("punk", "punk", "punk"),
    ("pop", "pop", "pop"),
    ("elettronica", "electronic", "elettronica"),
    ("electronic", "electronic", "elettronica"),
    ("techno", "techno", "techno"),
    ("house", "house", "house"),
    ("indie", "indie", "indie"),
    ("jazz", "jazz", "jazz"),
    ("classica", "classical", "musica classica"),
    ("classical", "classical", "musica classica"),
    ("italiana", "italian hits", "musica italiana"),
    ("italiano", "italian hits", "musica italiana"),
    ("cantautori", "cantautori italiani", "cantautori"),
    ("lofi", "lo-fi", "lo-fi"),
    ("jpop", "j-pop", "J-Pop"),
    ("kpop", "k-pop", "K-Pop"),
    ("reggaeton", "reggaeton", "reggaeton"),
    ("reggae", "reggae", "reggae"),
    ("blues", "blues", "blues"),
    ("soul", "soul", "soul"),
    ("funk", "funk", "funk"),
    ("disco", "disco", "disco"),
    ("country", "country", "country"),
    ("folk", "folk", "folk"),
];

/// The decades written out.
const DECADES: &[(&str, u16)] = &[
    ("cinquanta", 1950),
    ("sessanta", 1960),
    ("settanta", 1970),
    ("ottanta", 1980),
    ("novanta", 1990),
    ("duemila", 2000),
];

/// A request, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DjRequest {
    /// The text as written, trimmed: what the frontends show.
    pub text: String,
    pub vibe: Option<DjVibe>,
    /// The years asked for («anni 80», «1994»).
    pub years: Option<RangeInclusive<u16>>,
    /// The genre as the catalogue calls it and as the DJ says it.
    genre: Option<(&'static str, &'static str)>,
    /// What none of the vocabularies knows: an artist, a title.
    name: Vec<String>,
    /// The whole request without the words that only say «play».
    phrase: String,
}

impl DjRequest {
    /// `None` if there is nothing to look for in the text. Pure.
    pub fn parse(text: &str) -> Option<Self> {
        let text: String = text.trim().chars().take(MAX_REQUEST_CHARS).collect();
        let normal = normalize_text(&text);
        let words: Vec<&str> = normal.split_whitespace().collect();
        let start = words.iter().position(|word| !COMMANDS.contains(word))?;
        let words = &words[start..];

        let mut request =
            Self { text, vibe: None, years: None, genre: None, name: Vec::new(), phrase: words.join(" ") };
        let mut ix = 0;
        while let Some(&word) = words.get(ix) {
            let next = words.get(ix + 1).copied();
            if let Some((years, used)) = years_at(word, next) {
                request.years.get_or_insert(years);
                ix += used;
                continue;
            }
            let pair = next.map(|next| format!("{word} {next}"));
            let genre = |name: &str| GENRES.iter().find(|(key, ..)| *key == name);
            if let Some((_, term, said)) = pair.as_deref().and_then(genre) {
                request.genre.get_or_insert((term, said));
                ix += 2;
                continue;
            }
            if let Some((_, term, said)) = genre(word) {
                request.genre.get_or_insert((term, said));
            } else if let Some((vibe, _)) = MOODS.iter().find(|(_, names)| names.contains(&word)) {
                request.vibe.get_or_insert(*vibe);
            } else if !FILLER.contains(&word) {
                request.name.push(word.to_owned());
            }
            ix += 1;
        }
        let empty = request.vibe.is_none()
            && request.years.is_none()
            && request.genre.is_none()
            && request.name.is_empty();
        (!empty).then_some(request)
    }

    /// Only a mood was asked for: the listener's own music answers, without a search.
    pub fn is_mood_only(&self) -> bool {
        self.years.is_none() && self.genre.is_none() && self.name.is_empty()
    }

    /// No artist and no title: a genre or a period, which the catalogue answers with a playlist and not with
    /// the songs that have that word in their title.
    pub fn is_theme(&self) -> bool {
        self.name.is_empty()
    }

    /// The texts to search for, the most faithful first. Pure.
    pub fn queries(&self) -> Vec<String> {
        if self.is_theme() {
            let term = self.genre.map_or("hits", |(term, _)| term);
            let decade = self.years.as_ref().map(|years| match (years.start(), years.end()) {
                (from, to) if from == to => format!(" {from}"),
                (from, _) if *from >= 2000 => format!(" {from}s"),
                (from, _) => format!(" {}s", from % 100),
            });
            return vec![format!("{term}{}", decade.unwrap_or_default())];
        }
        let name = self.name.join(" ");
        if name == self.phrase { vec![name] } else { vec![self.phrase.clone(), name] }
    }

    /// What the DJ calls the request aloud. Pure.
    pub fn spoken(&self) -> String {
        if !self.is_theme() {
            return self.text.clone();
        }
        let genre = self.genre.map(|(_, said)| said.to_owned());
        let years = self.years.as_ref().map(|years| match (years.start(), years.end()) {
            (from, to) if from == to => format!("del {from}"),
            (from, _) if *from >= 2000 => format!("anni {from}"),
            (from, _) => format!("anni {}", from % 100),
        });
        match (genre, years) {
            (Some(genre), Some(years)) => format!("{genre} {years}"),
            (Some(genre), None) => genre,
            (None, Some(years)) => format!("musica {years}"),
            (None, None) => self.text.clone(),
        }
    }

    /// `track` is what was asked for: its artist or title has every word of the name, and it is of the years
    /// asked for. A theme (genre or years alone) is never matched by name: a track does not say its genre.
    pub fn matches(&self, track: &Track) -> bool {
        if !self.in_years(track) || (self.is_theme() && (self.genre.is_some() || self.years.is_none())) {
            return false;
        }
        let text = normalize_text(&format!("{} {}", track.artist.name, track.title));
        self.name.iter().all(|wanted| text.split(' ').any(|word| word == wanted))
    }

    /// The track is of the years asked for. A track with no known date is not.
    pub fn in_years(&self, track: &Track) -> bool {
        let Some(years) = &self.years else { return true };
        let date = track.original_released_on.as_ref().or(track.released_on.as_ref());
        date.and_then(|date| date.get(..4)?.parse::<u16>().ok()).is_some_and(|year| years.contains(&year))
    }
}

/// The years the words at this point say, and how many words they take. Pure.
fn years_at(word: &str, next: Option<&str>) -> Option<(RangeInclusive<u16>, usize)> {
    if matches!(word, "anni" | "anno" | "decennio")
        && let Some(next) = next
        && let Some(from) = decade(next)
    {
        return Some((from..=from + 9, 2));
    }
    if word.ends_with('s')
        && let Some(from) = decade(word)
    {
        return Some((from..=from + 9, 1));
    }
    let year: u16 = word.parse().ok().filter(|year| (1920..=2099).contains(year))?;
    Some((year..=year, 1))
}

/// «80», «80s», «1980», «ottanta» → 1980. Pure.
fn decade(word: &str) -> Option<u16> {
    if let Some((_, from)) = DECADES.iter().find(|(name, _)| *name == word) {
        return Some(*from);
    }
    let number: u16 = word.strip_suffix('s').unwrap_or(word).parse().ok()?;
    match number {
        0 | 10 | 20 => Some(2000 + number),
        30..=90 if number.is_multiple_of(10) => Some(1900 + number),
        1920..=2090 if number.is_multiple_of(10) => Some(number),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;
    use crate::api::models::fixtures::track;

    fn parse(text: &str) -> DjRequest {
        DjRequest::parse(text).unwrap_or_else(|| panic!("«{text}» is a request"))
    }

    #[test]
    fn a_genre_a_decade_and_a_mood_are_read_together() {
        let request = parse("Metti rock anni '80 per correre!");
        assert_eq!(request.vibe, Some(DjVibe::Energia));
        assert_eq!(request.years, Some(1980..=1989));
        assert!(request.is_theme() && !request.is_mood_only());
        assert_eq!(request.queries(), ["rock 80s"]);
        assert_eq!(request.spoken(), "rock anni 80");
    }

    #[test]
    fn decades_are_read_however_they_are_written() {
        for text in ["anni 90", "90s", "1990s", "anni novanta", "musica anni 1990"] {
            assert_eq!(parse(text).years, Some(1990..=1999), "{text}");
        }
        assert_eq!(parse("anni duemila").years, Some(2000..=2009));
        assert_eq!(parse("anni 10").years, Some(2010..=2019));
        assert_eq!(parse("canzoni del 1994").years, Some(1994..=1994));
        assert_eq!(parse("anni 2000").queries(), ["hits 2000s"]);
    }

    #[test]
    fn a_mood_alone_needs_no_search() {
        for (text, vibe) in [
            ("qualcosa di calmo", DjVibe::Notturno),
            ("fammi ballare", DjVibe::Energia),
            ("musica per studiare", DjVibe::Focus),
            ("fammi scoprire qualcosa di nuovo", DjVibe::Scoperta),
        ] {
            let request = parse(text);
            assert_eq!(request.vibe, Some(vibe), "{text}");
            assert!(request.is_mood_only(), "{text}");
        }
    }

    #[test]
    fn a_name_is_searched_whole_first_then_without_the_known_words() {
        assert_eq!(parse("Lucio Dalla").queries(), ["lucio dalla"]);
        assert_eq!(parse("metti Lucio Dalla").queries(), ["lucio dalla"]);
        // A title made of known words is not taken apart.
        assert_eq!(parse("Notte prima degli esami").queries(), ["notte prima degli esami", "prima esami"]);
        assert_eq!(parse("qualcosa di triste di Adele").queries()[1], "adele");
    }

    #[test]
    fn a_text_with_nothing_to_look_for_is_no_request() {
        for text in ["", "   ", "metti", "metti qualcosa", "?!"] {
            assert_eq!(DjRequest::parse(text), None, "«{text}»");
        }
        assert!(parse(&"a b c ".repeat(200)).text.chars().count() <= MAX_REQUEST_CHARS);
    }

    #[test]
    fn tracks_are_matched_by_whole_words_and_years() {
        let mut song = track(1);
        song.artist = ArtistRef::new(song.artist.id, "Lucio Dalla".to_owned());
        song.title = "Caruso".into();
        song.released_on = Some("1986-10-10".into());
        assert!(parse("Lucio Dalla").matches(&song));
        assert!(parse("Dalla anni 80").matches(&song));
        assert!(!parse("Dalla anni 90").matches(&song));
        assert!(!parse("Luc").matches(&song), "whole words only");
        assert!(parse("anni 80").matches(&song), "a period alone is matched by the date");
        assert!(!parse("rock anni 80").matches(&song), "the track does not say its genre");
        song.released_on = None;
        assert!(!parse("Dalla anni 80").matches(&song), "no date, no claim");
    }
}
