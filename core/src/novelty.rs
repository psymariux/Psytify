//! Whether a release is really «new»: the one rule every surface uses before it shows «Nuova uscita».
//!
//! The backend's `created_at` is the day a track entered the catalogue (indexed, imported, re-indexed): it
//! says nothing about when the music came out, so it is never used to decide. A release is new only when
//! an *original release date* is present, valid, not in the future beyond a small tolerance, precise to the
//! day, within [`NEW_WINDOW_DAYS`], and nothing says the release is a reissue. When anything is missing or
//! ambiguous the answer is "not new": a missing label is better than a wrong one.

use std::time::{SystemTime, UNIX_EPOCH};

/// How many days after its release a record still counts as new: eight weeks. Long enough to cover a
/// listener who opens the app every few weeks, short enough that «new» stays a statement about the present
/// (a quarter-long window would label last season's records as new).
pub const NEW_WINDOW_DAYS: i64 = 56;
/// Days a release date may be after today and still be new: time zones and a release published at midnight.
/// Further ahead is an announcement, not a release.
pub const FUTURE_TOLERANCE_DAYS: i64 = 2;
/// The earliest year accepted: before recorded music there is no valid release date.
const EARLIEST_YEAR: i32 = 1860;
/// A year in the title this much older than the release date marks an anniversary or reissue edition.
const FAR_OLDER_YEARS: i32 = 5;

/// A release date as the backend writes it: `2026-12-04`, or only `2026-12` or `2026`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseDate {
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
}

impl ReleaseDate {
    /// A complete date, `None` if it does not exist on the calendar.
    pub fn ymd(year: i32, month: u8, day: u8) -> Option<Self> {
        let date = Self { year, month: Some(month), day: Some(day) };
        date.is_valid().then_some(date)
    }

    /// Reads `YYYY`, `YYYY-MM` or `YYYY-MM-DD`, with an optional time after a `T` or a space
    /// (`2026-12-04T10:00:00Z`). Anything else, or a date that does not exist, is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let date = text.trim().split(['T', ' ']).next()?;
        let mut parts = date.split('-');
        let year = digits(parts.next()?, 4)?;
        let month = match parts.next() {
            Some(text) => Some(digits(text, 2)?),
            None => None,
        };
        let day = match parts.next() {
            Some(text) => Some(digits(text, 2)?),
            None => None,
        };
        if parts.next().is_some() {
            return None;
        }
        let parsed = Self {
            year: i32::try_from(year).ok()?,
            month: month.map(|m| u8::try_from(m).unwrap_or(0)),
            day: day.map(|d| u8::try_from(d).unwrap_or(0)),
        };
        parsed.is_valid().then_some(parsed)
    }

    fn is_valid(&self) -> bool {
        if !(EARLIEST_YEAR..=9999).contains(&self.year) {
            return false;
        }
        match (self.month, self.day) {
            (None, None) => true,
            (Some(month), None) => (1..=12).contains(&month),
            (Some(month), Some(day)) => (1..=days_in_month(self.year, month)).contains(&day),
            (None, Some(_)) => false,
        }
    }

    /// Whether the date is known to the day.
    pub fn is_exact(&self) -> bool {
        self.day.is_some()
    }

    /// The first day the date can mean (`2026` is 1 January).
    fn first_day(&self) -> i64 {
        days_from_civil(self.year, self.month.unwrap_or(1), self.day.unwrap_or(1))
    }

    /// The last day the date can mean (`2026-02` is 28 February).
    fn last_day(&self) -> i64 {
        let month = self.month.unwrap_or(12);
        days_from_civil(self.year, month, self.day.unwrap_or_else(|| days_in_month(self.year, month)))
    }

    /// Whether two dates tell the same story at the precision they share (`2026` and `2026-12-04` agree).
    fn agrees_with(&self, other: &Self) -> bool {
        if self.year != other.year {
            return false;
        }
        match (self.month, other.month) {
            (Some(a), Some(b)) if a != b => return false,
            (Some(_), Some(_)) => {}
            _ => return true,
        }
        !matches!((self.day, other.day), (Some(a), Some(b)) if a != b)
    }

    /// The more precise of two agreeing dates.
    fn merged(self, other: Self) -> Self {
        Self { year: self.year, month: self.month.or(other.month), day: self.day.or(other.day) }
    }

    /// `04.12.2026`: how the Home shows a complete date. A partial date shows only its year.
    pub fn dotted(&self) -> String {
        match (self.month, self.day) {
            (Some(month), Some(day)) => format!("{day:02}.{month:02}.{}", self.year),
            _ => self.year.to_string(),
        }
    }

    /// `2026-12-04`: the date as the backend writes it (a partial date keeps only what it has).
    pub fn iso(&self) -> String {
        match (self.month, self.day) {
            (Some(month), Some(day)) => format!("{:04}-{month:02}-{day:02}", self.year),
            (Some(month), None) => format!("{:04}-{month:02}", self.year),
            _ => format!("{:04}", self.year),
        }
    }

    /// The date `days` later (earlier if negative); a complete date.
    pub fn plus_days(&self, days: i64) -> Self {
        Self::from_days(self.to_days() + days)
    }

    /// Today in UTC.
    pub fn today() -> Self {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Self::from_days(i64::try_from(seconds / 86_400).unwrap_or(0))
    }

    /// The date `days` after 1970-01-01.
    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self {
            year: i32::try_from(year).unwrap_or(1970),
            month: u8::try_from(month).ok(),
            day: u8::try_from(day).ok(),
        }
    }

    /// Days after 1970-01-01 for a complete date.
    pub fn to_days(&self) -> i64 {
        self.first_day()
    }
}

fn digits(text: &str, len: usize) -> Option<u32> {
    (text.len() == len && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok())?
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days from 1970-01-01 to the given civil date (proleptic Gregorian).
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Why a release is not new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The backend gave no release date at all.
    NoDate,
    /// The only date is when the track entered the catalogue: that is not a release date.
    AddedDateOnly,
    /// A date that is not a date (`2026-13-40`, `ieri`), or a year before recorded music.
    InvalidDate,
    /// The release date is further ahead than the tolerance: an announcement.
    Future,
    /// Released more than [`NEW_WINDOW_DAYS`] ago.
    TooOld,
    /// A reissue, remaster, deluxe or anniversary edition, with no recent original date to vouch for it.
    Reissue,
    /// The sources disagree, or the date is too coarse (only a year or a month) to tell.
    Ambiguous,
}

/// The answer of [`assess`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assessment {
    /// The original release date, the earliest the sources give: the date to show next to a «new» label.
    pub date: Option<ReleaseDate>,
    pub status: Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    New,
    NotNew(Reason),
}

impl Assessment {
    pub fn is_new(&self) -> bool {
        self.status == Status::New
    }

    /// The date for the «Nuova uscita» label, only when the release is new.
    pub fn new_on(&self) -> Option<ReleaseDate> {
        self.date.filter(|_| self.is_new())
    }

    fn not_new(date: Option<ReleaseDate>, reason: Reason) -> Self {
        Self { date, status: Status::NotNew(reason) }
    }

    /// The unknown: no date, nothing to say.
    pub const UNKNOWN: Self = Self { date: None, status: Status::NotNew(Reason::NoDate) };
}

/// What is known of a release, as the backend gave it. Every date is the raw text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Facts<'a> {
    /// The album's title, or the single's.
    pub title: &'a str,
    /// The titles of its tracks: only strong marks («Remastered») are read from them.
    pub track_titles: &'a [&'a str],
    /// The release date of this edition, one entry per track that has one.
    pub released_on: &'a [&'a str],
    /// The date of the first publication, when the backend knows the edition is a later one.
    pub original_on: &'a [&'a str],
    /// When the track entered the catalogue. Only used to say "that is not a release date".
    pub added_on: Option<&'a str>,
}

/// Decides whether a release is new on `today`. Pure: the only clock is the argument.
pub fn assess(facts: &Facts<'_>, today: ReleaseDate) -> Assessment {
    let released = match combine(facts.released_on) {
        Ok(date) => date,
        Err(reason) => return Assessment::not_new(None, reason),
    };
    let original = match combine(facts.original_on) {
        Ok(date) => date,
        Err(reason) => return Assessment::not_new(None, reason),
    };

    // Where the dates tell different stories the earliest is the original; the release is ambiguous.
    let (date, conflict) = match (released, original) {
        (None, None) => {
            let added = facts.added_on.is_some_and(|text| !text.trim().is_empty());
            let reason = if added { Reason::AddedDateOnly } else { Reason::NoDate };
            return Assessment::not_new(None, reason);
        }
        (Some(date), None) | (None, Some(date)) => (date, false),
        (Some(a), Some(b)) if a.agrees_with(&b) => (a.merged(b), false),
        (Some(a), Some(b)) => (if a.first_day() <= b.first_day() { a } else { b }, true),
    };

    let today_days = today.to_days();
    if date.first_day() > today_days + FUTURE_TOLERANCE_DAYS {
        return Assessment::not_new(Some(date), Reason::Future);
    }
    // The latest day the date can mean is already out of the window: old whatever the missing precision.
    let window_start = today_days - NEW_WINDOW_DAYS;
    let marked = reissue_marked(facts, date.year);
    if date.last_day() < window_start {
        let reason = if conflict || marked { Reason::Reissue } else { Reason::TooOld };
        return Assessment::not_new(Some(date), reason);
    }
    if !date.is_exact() || conflict {
        return Assessment::not_new(Some(date), Reason::Ambiguous);
    }
    // The title says it is an edition of something older: it is new only if the original date, given
    // separately, is itself recent (and it is: `original` agrees with the date, or is the date).
    if marked && original.is_none() {
        return Assessment::not_new(Some(date), Reason::Reissue);
    }
    Assessment { date: Some(date), status: Status::New }
}

/// The dates of one field merged: all must agree. `Ok(None)` when the field is empty.
fn combine(values: &[&str]) -> Result<Option<ReleaseDate>, Reason> {
    let mut merged: Option<ReleaseDate> = None;
    for text in values.iter().filter(|text| !text.trim().is_empty()) {
        let date = ReleaseDate::parse(text).ok_or(Reason::InvalidDate)?;
        merged = match merged {
            None => Some(date),
            Some(known) if known.agrees_with(&date) => Some(known.merged(date)),
            Some(_) => return Err(Reason::Ambiguous),
        };
    }
    Ok(merged)
}

/// Whether the titles say this is a reissue, remaster, deluxe or anniversary edition.
fn reissue_marked(facts: &Facts<'_>, release_year: i32) -> bool {
    has_edition_marker(facts.title, release_year)
        || facts
            .track_titles
            .iter()
            .any(|title| words(title).iter().any(|w| STRONG.iter().any(|s| w.starts_with(s))))
}

/// Word stems that name a later edition of older music.
const EDITION: [&str; 11] = [
    "remaster",
    "rimasteriz",
    "deluxe",
    "anniversar",
    "reissue",
    "rerelease",
    "rerecorded",
    "expanded",
    "edition",
    "edizione",
    "ristamp",
];
const EDITION_MORE: [&str; 2] = ["riedizione", "reedicion"];
/// The marks strong enough to trust in a track's title.
const STRONG: [&str; 5] = ["remaster", "rimasteriz", "reissue", "rerelease", "rerecorded"];

/// The lower-case words of a title. "Re-issue" and "Re-release" are one word.
fn words(title: &str) -> Vec<String> {
    let flat = title.to_lowercase().replace(['-', '\u{2010}', '\u{2011}'], "");
    flat.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Whether a release's title carries an edition mark, or a year far older than `release_year`
/// («OK Computer OKNOTOK 1997 2017»).
pub fn has_edition_marker(title: &str, release_year: i32) -> bool {
    words(title).iter().any(|word| {
        EDITION.iter().chain(EDITION_MORE.iter()).any(|stem| word.starts_with(stem))
            || (word.len() == 4
                && word.bytes().all(|b| b.is_ascii_digit())
                && word.parse::<i32>().is_ok_and(|year| {
                    (1900..=release_year).contains(&year) && release_year - year >= FAR_OLDER_YEARS
                }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> ReleaseDate {
        ReleaseDate::ymd(2026, 12, 10).unwrap()
    }

    fn facts<'a>(title: &'a str, released: &'a [&'a str]) -> Facts<'a> {
        Facts { title, released_on: released, ..Facts::default() }
    }

    fn reason(facts: &Facts<'_>) -> Reason {
        match assess(facts, today()).status {
            Status::NotNew(reason) => reason,
            Status::New => panic!("expected a release that is not new"),
        }
    }

    #[test]
    fn a_true_new_album_is_new_with_its_original_date() {
        let found = assess(&facts("Banchi di sabbia", &["2026-12-04"]), today());
        assert!(found.is_new());
        assert_eq!(found.new_on().unwrap().dotted(), "04.12.2026");
    }

    #[test]
    fn the_window_is_eight_weeks_and_its_edge_is_inclusive() {
        // 2026-12-10 minus 56 days is 2026-10-15.
        assert!(assess(&facts("A", &["2026-10-15"]), today()).is_new());
        assert_eq!(reason(&facts("A", &["2026-10-14"])), Reason::TooOld);
    }

    #[test]
    fn an_album_of_the_nineties_with_a_fresh_catalogue_date_is_not_new() {
        // OK Computer: released in 1997, indexed on 2026-12-04.
        let ok = Facts {
            title: "OK Computer",
            released_on: &["1997-05-21"],
            added_on: Some("2026-12-04T09:00:00Z"),
            ..Facts::default()
        };
        assert_eq!(reason(&ok), Reason::TooOld);
        let eighties =
            Facts { title: "Thriller", released_on: &["1982-11-30"], added_on: Some("2026-12-09"), ..ok };
        assert_eq!(reason(&eighties), Reason::TooOld);
    }

    #[test]
    fn a_catalogue_date_alone_is_never_a_release_date() {
        let only_added =
            Facts { title: "No Surprises", added_on: Some("2026-12-04T09:00:00Z"), ..Facts::default() };
        let found = assess(&only_added, today());
        assert_eq!(found.status, Status::NotNew(Reason::AddedDateOnly));
        assert!(found.date.is_none() && found.new_on().is_none());
    }

    #[test]
    fn a_missing_date_is_not_new() {
        assert_eq!(reason(&facts("Senza data", &[])), Reason::NoDate);
        assert_eq!(reason(&facts("Vuota", &["", "  "])), Reason::NoDate);
        assert_eq!(assess(&Facts::default(), today()), Assessment::UNKNOWN);
    }

    #[test]
    fn a_malformed_date_is_not_new() {
        for text in [
            "ieri",
            "2026-13-01",
            "2026-02-30",
            "2025-02-29",
            "2026-12-4",
            "20261204",
            "0000-00-00",
            "1700-01-01",
            "2026-12-04-01",
            "2026--12",
        ] {
            assert_eq!(reason(&facts("A", &[text])), Reason::InvalidDate, "{text}");
        }
        // One broken date among good ones is enough to distrust the release.
        assert_eq!(reason(&facts("A", &["2026-12-04", "boh"])), Reason::InvalidDate);
    }

    #[test]
    fn a_date_with_a_time_is_read_by_its_day() {
        assert!(assess(&facts("A", &["2026-12-04T10:00:00Z"]), today()).is_new());
        assert!(assess(&facts("A", &["2026-12-04 10:00:00"]), today()).is_new());
    }

    #[test]
    fn a_leap_day_exists_only_in_a_leap_year() {
        assert!(ReleaseDate::parse("2024-02-29").is_some());
        assert!(ReleaseDate::parse("2000-02-29").is_some());
        assert!(ReleaseDate::parse("1900-02-29").is_none());
    }

    #[test]
    fn a_future_date_is_new_only_within_the_tolerance() {
        assert!(assess(&facts("A", &["2026-12-12"]), today()).is_new(), "two days ahead");
        assert_eq!(reason(&facts("A", &["2026-12-13"])), Reason::Future);
        assert_eq!(reason(&facts("A", &["2027-03-01"])), Reason::Future);
        assert_eq!(reason(&facts("A", &["2027"])), Reason::Future);
    }

    #[test]
    fn a_single_follows_the_same_rule() {
        assert!(assess(&facts("Un singolo", &["2026-12-01"]), today()).is_new());
        assert_eq!(reason(&facts("No Surprises", &["1998-01-12"])), Reason::TooOld);
        assert_eq!(reason(&facts("No Surprises (2009 Remaster)", &["2026-12-01"])), Reason::Reissue);
    }

    #[test]
    fn a_remaster_or_deluxe_of_old_music_is_a_reissue() {
        for title in [
            "OK Computer (Remastered)",
            "Abbey Road (Deluxe Edition)",
            "Nevermind (30th Anniversary)",
            "Nevermind - 30th Anniversary Super Deluxe",
            "Rumours Expanded",
            "Blue (Re-issue)",
            "Blue (Re-release)",
            "Kind of Blue Legacy Edition",
            "Parallelo (rimasterizzato)",
            "Il disco (ristampa)",
            "Il disco - Edizione speciale",
            "REMASTER 2011",
        ] {
            // The date is the reissue's, fresh; the original is not known.
            assert_eq!(reason(&facts(title, &["2026-12-01"])), Reason::Reissue, "{title}");
        }
    }

    #[test]
    fn a_reissue_with_an_old_original_date_is_a_reissue_and_never_new() {
        let reissue = Facts {
            title: "OK Computer OKNOTOK 1997 2017",
            released_on: &["2026-12-01"],
            original_on: &["1997-05-21"],
            ..Facts::default()
        };
        let found = assess(&reissue, today());
        assert_eq!(found.status, Status::NotNew(Reason::Reissue));
        assert_eq!(found.date.unwrap().year, 1997, "the original date, not the reissue's");
    }

    #[test]
    fn the_original_date_is_the_one_to_show() {
        let both = Facts {
            title: "A",
            released_on: &["2026-12-04"],
            original_on: &["2026-12-04"],
            ..Facts::default()
        };
        assert_eq!(assess(&both, today()).new_on().unwrap().dotted(), "04.12.2026");
    }

    #[test]
    fn an_edition_of_a_recent_original_is_new() {
        let deluxe = Facts {
            title: "Nuovo disco (Deluxe)",
            released_on: &["2026-12-01"],
            original_on: &["2026-12-01"],
            ..Facts::default()
        };
        assert!(assess(&deluxe, today()).is_new());
        // A deluxe with the original published long before is not.
        let later = Facts { original_on: &["2026-03-01"], ..deluxe };
        assert!(!assess(&later, today()).is_new());
    }

    #[test]
    fn a_year_far_older_than_the_date_in_the_title_marks_a_reissue() {
        assert_eq!(reason(&facts("OK Computer OKNOTOK 1997 2017", &["2026-12-01"])), Reason::Reissue);
        assert_eq!(reason(&facts("Live 1985", &["2026-12-01"])), Reason::Reissue);
        // A recent year or a number that is not a past year is no mark.
        assert!(assess(&facts("Estate 2026", &["2026-12-01"]), today()).is_new());
        assert!(assess(&facts("2112", &["2026-12-01"]), today()).is_new());
        assert!(assess(&facts("Track 12", &["2026-12-01"]), today()).is_new());
    }

    #[test]
    fn a_remaster_among_the_track_titles_marks_a_reissue() {
        let tracks = ["Intro", "Song - 2011 Remaster"];
        let album =
            Facts { title: "Nome", track_titles: &tracks, released_on: &["2026-12-01"], ..Facts::default() };
        assert_eq!(reason(&album), Reason::Reissue);
        // Only strong marks count in a track title: a track called "Deluxe" does not condemn the album.
        let tracks = ["Deluxe", "Edition"];
        let album = Facts { track_titles: &tracks, ..album };
        assert!(assess(&album, today()).is_new());
    }

    #[test]
    fn an_original_year_that_disagrees_with_the_release_date_is_never_new() {
        // Reissue dated recently, original years before.
        let reissue = Facts {
            title: "Disco",
            released_on: &["2026-12-01"],
            original_on: &["2019"],
            ..Facts::default()
        };
        let found = assess(&reissue, today());
        assert_eq!(found.status, Status::NotNew(Reason::Reissue));
        assert_eq!(found.date.unwrap().year, 2019, "the earliest is the date kept");
        // Both recent, but not the same day: ambiguous, still not new.
        let split = Facts {
            title: "Disco",
            released_on: &["2026-12-04"],
            original_on: &["2026-11-20"],
            ..Facts::default()
        };
        let found = assess(&split, today());
        assert_eq!(found.status, Status::NotNew(Reason::Ambiguous));
        assert_eq!(found.date.unwrap().dotted(), "20.11.2026");
    }

    #[test]
    fn a_year_and_a_day_of_that_year_agree() {
        let facts = Facts {
            title: "Disco",
            released_on: &["2026-12-04"],
            original_on: &["2026"],
            ..Facts::default()
        };
        assert!(assess(&facts, today()).is_new());
    }

    #[test]
    fn a_date_too_coarse_to_place_in_the_window_is_ambiguous() {
        assert_eq!(reason(&facts("Disco", &["2026"])), Reason::Ambiguous);
        assert_eq!(reason(&facts("Disco", &["2026-12"])), Reason::Ambiguous);
        assert_eq!(reason(&facts("Disco", &["2026-10"])), Reason::Ambiguous);
        // But a coarse date that is surely old is simply old.
        assert_eq!(reason(&facts("Disco", &["1997"])), Reason::TooOld);
        assert_eq!(reason(&facts("Disco", &["2026-08"])), Reason::TooOld);
    }

    #[test]
    fn the_tracks_of_one_release_must_agree() {
        assert!(assess(&facts("Disco", &["2026-12-04", "2026-12-04", ""]), today()).is_new());
        assert_eq!(reason(&facts("Disco", &["2026-12-04", "2026-12-01"])), Reason::Ambiguous);
    }

    #[test]
    fn days_and_dates_round_trip() {
        for (y, m, d) in
            [(1970, 1, 1), (2000, 2, 29), (2026, 12, 10), (1997, 5, 21), (1860, 1, 1), (2100, 3, 1)]
        {
            let date = ReleaseDate::ymd(y, m, d).unwrap();
            assert_eq!(ReleaseDate::from_days(date.to_days()), date);
        }
        assert_eq!(ReleaseDate::ymd(1970, 1, 1).unwrap().to_days(), 0);
        assert_eq!(
            ReleaseDate::ymd(2026, 12, 10).unwrap().to_days()
                - ReleaseDate::ymd(2026, 10, 15).unwrap().to_days(),
            56
        );
    }

    #[test]
    fn a_date_writes_back_as_the_backend_does() {
        let date = ReleaseDate::ymd(2026, 12, 4).unwrap();
        assert_eq!(date.iso(), "2026-12-04");
        assert_eq!(ReleaseDate::parse(&date.iso()), Some(date));
        assert_eq!(date.plus_days(-4).iso(), "2026-11-30");
        assert_eq!(ReleaseDate::parse("1997-05").unwrap().iso(), "1997-05");
        assert_eq!(ReleaseDate::parse("1997").unwrap().iso(), "1997");
    }

    #[test]
    fn today_is_a_plausible_date() {
        assert!(ReleaseDate::today().year >= 2025);
        assert!(ReleaseDate::today().is_exact());
    }

    #[test]
    fn a_partial_date_shows_only_its_year() {
        assert_eq!(ReleaseDate::parse("1997-05").unwrap().dotted(), "1997");
        assert_eq!(ReleaseDate::parse("1997-05-21").unwrap().dotted(), "21.05.1997");
    }
}
