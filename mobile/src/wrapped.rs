//! Psytify Wrapped as the app shows it: the core's `WrappedReport` shaped for the story's slides, the
//! numbers already worded as the desktop's story words them (`desktop/src/app/wrapped_page.rs`, D-039):
//! Italian thousands («12.345»), the minutes as days or hours («1,7 giorni»), the four parts of the day
//! with their share and the peak, the aura with its description. The slides come as a list, so an empty
//! report is the one calm slide and the app never draws a slide it has nothing for.

use psytify_core::snapshot::{ListeningAura, TimeOfDayProfile, WrappedReport};

use crate::playback::TrackItem;

/// One slide of the story, in the order the story tells them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WrappedSlide {
    /// «Il tuo 2026 in musica».
    Intro,
    /// The minutes listened.
    Minutes,
    /// The part of the day that is yours.
    Moment,
    /// The top artist.
    Artist,
    /// The top five artists.
    Artists,
    /// The top song.
    Song,
    /// The top five songs.
    Songs,
    /// The listening aura and what the year added up to.
    Aura,
    /// The card: the year in one screen, with «Salva come playlist».
    Summary,
    /// Nothing listened yet: «Ascolta un po' di musica e torna qui».
    Empty,
}

/// A part of the day, as the report counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DayPeriod {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl DayPeriod {
    const ALL: [Self; 4] = [Self::Morning, Self::Afternoon, Self::Evening, Self::Night];

    fn label(self) -> &'static str {
        match self {
            Self::Morning => "Mattina",
            Self::Afternoon => "Pomeriggio",
            Self::Evening => "Sera",
            Self::Night => "Notte",
        }
    }

    /// «Ascolti di più …».
    fn phrase(self) -> &'static str {
        match self {
            Self::Morning => "di mattina",
            Self::Afternoon => "nel pomeriggio",
            Self::Evening => "di sera",
            Self::Night => "di notte",
        }
    }

    /// The hours it covers.
    fn hours(self) -> &'static str {
        match self {
            Self::Morning => "06–12",
            Self::Afternoon => "12–18",
            Self::Evening => "18–22",
            Self::Night => "22–06",
        }
    }

    /// The part of an hour (`0..=23`), with the report's boundaries.
    fn of_hour(hour: u8) -> Self {
        match hour {
            6..=11 => Self::Morning,
            12..=17 => Self::Afternoon,
            18..=21 => Self::Evening,
            _ => Self::Night,
        }
    }

    fn plays(self, profile: &TimeOfDayProfile) -> u32 {
        match self {
            Self::Morning => profile.morning_plays,
            Self::Afternoon => profile.afternoon_plays,
            Self::Evening => profile.evening_plays,
            Self::Night => profile.night_plays,
        }
    }
}

/// The part of the day with the most plays (the earlier one on a tie); with no counts, the peak hour's.
fn peak_period(profile: &TimeOfDayProfile) -> Option<DayPeriod> {
    let best = DayPeriod::ALL
        .iter()
        .copied()
        .rev()
        .max_by_key(|&period| period.plays(profile))
        .filter(|&period| period.plays(profile) > 0);
    best.or_else(|| profile.peak_hour.filter(|&hour| hour < 24).map(DayPeriod::of_hour))
}

/// One bar of the part-of-the-day chart.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DayPart {
    pub period: DayPeriod,
    pub label: String,
    /// «06–12».
    pub hours: String,
    pub plays: u32,
    /// Of all the plays the four parts count, rounded down; 0 with none.
    pub share_percent: u32,
    /// The bar as a fraction of the tallest one, in percent (0 for an empty part, at least 3 otherwise).
    pub height_percent: u32,
    /// The part of the day that is yours: the one bar in the accent.
    pub peak: bool,
}

/// The aura, which the app draws with its own glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AuraKind {
    AudiofiloPuro,
    Nottambulo,
    Mattiniero,
    EsploratoreSonoro,
    FanDevoto,
    RitmoQuotidiano,
}

impl From<ListeningAura> for AuraKind {
    fn from(aura: ListeningAura) -> Self {
        match aura {
            ListeningAura::AudiofiloPuro => Self::AudiofiloPuro,
            ListeningAura::Nottambulo => Self::Nottambulo,
            ListeningAura::Mattiniero => Self::Mattiniero,
            ListeningAura::EsploratoreSonoro => Self::EsploratoreSonoro,
            ListeningAura::FanDevoto => Self::FanDevoto,
            ListeningAura::RitmoQuotidiano => Self::RitmoQuotidiano,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WrappedArtistItem {
    pub id: String,
    pub name: String,
    pub plays: u32,
    /// «12.345».
    pub plays_text: String,
    /// Of the whole year, in percent.
    pub share_percent: u32,
    pub cover_url: Option<String>,
    /// The song of this artist the person loved most.
    pub top_track: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WrappedTrackItem {
    pub track: TrackItem,
    pub plays: u32,
    /// «1.234».
    pub plays_text: String,
    /// The time those plays took, in words: «48 min», «2 h».
    pub time_text: String,
}

/// The year in listening at one publication.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WrappedSnapshot {
    /// The core's Wrapped version: it grows with every change of the report.
    pub version: u64,
    pub year: u32,
    /// Nothing listened yet: the story is one calm slide.
    pub empty: bool,
    /// The slides to tell, in order.
    pub slides: Vec<WrappedSlide>,
    pub total_plays: u64,
    pub total_minutes: u64,
    /// «12.345».
    pub minutes_text: String,
    /// What the minutes come to: «1,7 giorni», «12 giorni», «5 h 20 min».
    pub span_text: String,
    pub plays_text: String,
    pub unique_tracks: u64,
    pub unique_tracks_text: String,
    pub unique_artists: u64,
    pub unique_artists_text: String,
    /// Up to ten, the most played first; the story shows five.
    pub top_artists: Vec<WrappedArtistItem>,
    pub top_tracks: Vec<WrappedTrackItem>,
    pub lossless_percent: u32,
    pub aura: AuraKind,
    pub aura_label: String,
    pub aura_description: String,
    /// The four parts of the day, morning to night.
    pub parts: Vec<DayPart>,
    pub peak_period: Option<DayPeriod>,
    /// «di sera», or «in ogni momento» with no counts.
    pub peak_phrase: String,
    pub peak_hour: Option<u32>,
    /// «22:00», or «—».
    pub peak_hour_text: String,
    /// The report holds songs to save as a playlist («Salva come playlist»).
    pub can_save: bool,
}

impl WrappedSnapshot {
    pub fn of(version: u64, report: &WrappedReport) -> Self {
        let profile = &report.time_profile;
        let peak = peak_period(profile);
        let tallest = DayPeriod::ALL.iter().map(|period| period.plays(profile)).max().unwrap_or(0);
        let total: u64 = DayPeriod::ALL.iter().map(|period| u64::from(period.plays(profile))).sum();
        let parts = DayPeriod::ALL
            .iter()
            .map(|&period| {
                let plays = period.plays(profile);
                DayPart {
                    period,
                    label: period.label().to_owned(),
                    hours: period.hours().to_owned(),
                    plays,
                    share_percent: share(u64::from(plays), total),
                    height_percent: bar_percent(plays, tallest),
                    peak: peak == Some(period),
                }
            })
            .collect();
        let top_artists: Vec<_> = report
            .top_artists
            .iter()
            .map(|artist| WrappedArtistItem {
                id: artist.id.to_string(),
                name: artist.name.clone(),
                plays: artist.plays,
                plays_text: thousands(u64::from(artist.plays)),
                share_percent: u32::from(artist.share_percent),
                cover_url: artist.cover_url.clone(),
                top_track: artist.top_track.clone(),
            })
            .collect();
        let top_tracks: Vec<_> = report
            .top_tracks
            .iter()
            .map(|entry| WrappedTrackItem {
                track: TrackItem::of(&entry.track),
                plays: entry.plays,
                plays_text: thousands(u64::from(entry.plays)),
                time_text: crate::format::total(u64::from(entry.minutes) * 60_000),
            })
            .collect();
        Self {
            version,
            year: report.year,
            empty: report.is_empty(),
            slides: slides(report),
            total_plays: report.total_plays,
            total_minutes: report.total_minutes,
            minutes_text: thousands(report.total_minutes),
            span_text: span_of_music(report.total_minutes),
            plays_text: thousands(report.total_plays),
            unique_tracks: report.unique_tracks as u64,
            unique_tracks_text: thousands(report.unique_tracks as u64),
            unique_artists: report.unique_artists as u64,
            unique_artists_text: thousands(report.unique_artists as u64),
            top_artists,
            top_tracks,
            lossless_percent: u32::from(report.lossless_percent),
            aura: report.aura.into(),
            aura_label: report.aura.label().to_owned(),
            aura_description: report.aura.description().to_owned(),
            parts,
            peak_period: peak,
            peak_phrase: peak.map_or("in ogni momento", DayPeriod::phrase).to_owned(),
            peak_hour: profile.peak_hour.filter(|&hour| hour < 24).map(u32::from),
            peak_hour_text: match profile.peak_hour {
                Some(hour) if hour < 24 => format!("{hour:02}:00"),
                _ => "—".to_owned(),
            },
            can_save: !report.top_tracks.is_empty(),
        }
    }
}

/// The slides of the story: nine, one idea each; the artist and song slides only if there is one to
/// show; an empty report is the one calm slide.
pub(crate) fn slides(report: &WrappedReport) -> Vec<WrappedSlide> {
    if report.is_empty() {
        return vec![WrappedSlide::Empty];
    }
    let artists = !report.top_artists.is_empty();
    let songs = !report.top_tracks.is_empty();
    [
        (WrappedSlide::Intro, true),
        (WrappedSlide::Minutes, true),
        (WrappedSlide::Moment, true),
        (WrappedSlide::Artist, artists),
        (WrappedSlide::Artists, artists),
        (WrappedSlide::Song, songs),
        (WrappedSlide::Songs, songs),
        (WrappedSlide::Aura, true),
        (WrappedSlide::Summary, true),
    ]
    .into_iter()
    .filter_map(|(slide, shown)| shown.then_some(slide))
    .collect()
}

/// `part` of `total` in percent, rounded down; 0 with no total.
fn share(part: u64, total: u64) -> u32 {
    u32::try_from((part * 100).checked_div(total).unwrap_or(0)).unwrap_or(100)
}

/// A bar against the tallest: empty stays empty, any other keeps a visible sliver.
fn bar_percent(plays: u32, tallest: u32) -> u32 {
    if plays == 0 || tallest == 0 {
        return 0;
    }
    share(u64::from(plays), u64::from(tallest)).max(3)
}

/// `1234567` as `1.234.567` (Italian grouping).
pub(crate) fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    out
}

/// What the minutes come to, in the unit that reads best: days from a full day on, else hours and
/// minutes. «1,7 giorni», «12 giorni», «5 h 20 min».
pub(crate) fn span_of_music(minutes: u64) -> String {
    if minutes >= 24 * 60 {
        let days = minutes as f64 / (24.0 * 60.0);
        if days >= 10.0 {
            let whole = days.round() as u64;
            format!("{whole} giorni")
        } else {
            format!("{days:.1} giorni").replace('.', ",")
        }
    } else {
        // `format::total` rounds to the nearest minute; whole minutes are already that.
        let (hours, rest) = (minutes / 60, minutes % 60);
        match (hours, rest) {
            (0, m) => format!("{m} min"),
            (h, 0) => format!("{h} h"),
            (h, m) => format!("{h} h {m} min"),
        }
    }
}

/// The name of the playlist «Salva come playlist» makes of the year.
pub(crate) fn playlist_name(report: &WrappedReport) -> String {
    format!("Psytify Wrapped {}", report.year)
}

#[cfg(test)]
mod tests {
    use psytify_core::snapshot::{WrappedArtist, WrappedTrack};
    use uuid::Uuid;

    use super::*;
    use crate::test_support::track;

    fn report() -> WrappedReport {
        WrappedReport {
            year: 2026,
            total_plays: 1234,
            total_minutes: 2_500,
            unique_tracks: 3,
            unique_artists: 2,
            top_artists: vec![
                WrappedArtist {
                    id: Uuid::from_u128(7),
                    name: "Artist 1".into(),
                    plays: 900,
                    share_percent: 73,
                    cover_url: Some("https://archive.org/services/img/a".into()),
                    top_track: Some("Track 1".into()),
                },
                WrappedArtist {
                    id: Uuid::from_u128(8),
                    name: "Artist 2".into(),
                    plays: 334,
                    share_percent: 27,
                    cover_url: None,
                    top_track: None,
                },
            ],
            top_tracks: vec![
                WrappedTrack { track: track(1), plays: 1200, minutes: 3600 },
                WrappedTrack { track: track(2), plays: 34, minutes: 102 },
            ],
            lossless_percent: 64,
            aura: ListeningAura::Nottambulo,
            time_profile: TimeOfDayProfile {
                peak_hour: Some(23),
                morning_plays: 100,
                afternoon_plays: 200,
                evening_plays: 300,
                night_plays: 600,
                monthly_plays: [0; 12],
            },
            ..WrappedReport::default()
        }
    }

    #[test]
    fn the_full_story_is_nine_slides_in_the_desktops_order() {
        let snapshot = WrappedSnapshot::of(3, &report());
        use WrappedSlide::*;
        assert_eq!(snapshot.slides, [Intro, Minutes, Moment, Artist, Artists, Song, Songs, Aura, Summary]);
        assert_eq!((snapshot.version, snapshot.year, snapshot.empty), (3, 2026, false));
        assert!(snapshot.can_save);
    }

    #[test]
    fn an_empty_report_is_one_calm_slide_with_no_numbers_to_save() {
        let snapshot = WrappedSnapshot::of(1, &WrappedReport::default());
        assert!(snapshot.empty);
        assert_eq!(snapshot.slides, [WrappedSlide::Empty]);
        assert!(!snapshot.can_save);
        assert_eq!((snapshot.minutes_text.as_str(), snapshot.span_text.as_str()), ("0", "0 min"));
        assert_eq!(snapshot.peak_hour_text, "—");
        assert_eq!(snapshot.peak_phrase, "in ogni momento");
        assert!(snapshot.parts.iter().all(|part| part.plays == 0 && part.height_percent == 0 && !part.peak));
    }

    #[test]
    fn a_report_without_artists_skips_their_slides_only() {
        let mut report = report();
        report.top_artists.clear();
        let slides = WrappedSnapshot::of(1, &report).slides;
        assert!(!slides.contains(&WrappedSlide::Artist) && !slides.contains(&WrappedSlide::Artists));
        assert!(slides.contains(&WrappedSlide::Song) && slides.contains(&WrappedSlide::Songs));
        assert_eq!(slides.len(), 7);
    }

    #[test]
    fn the_numbers_are_worded_the_way_the_desktop_words_them() {
        let snapshot = WrappedSnapshot::of(1, &report());
        assert_eq!(snapshot.minutes_text, "2.500");
        assert_eq!(snapshot.span_text, "1,7 giorni");
        assert_eq!(snapshot.plays_text, "1.234");
        assert_eq!(snapshot.top_tracks[0].plays_text, "1.200");
        assert_eq!(snapshot.top_tracks[0].time_text, "60 h");
        assert_eq!(snapshot.top_tracks[1].time_text, "1 h 42 min");
        assert_eq!(snapshot.top_tracks[0].track.title, "Track 1");
        assert_eq!(snapshot.top_artists[0].plays_text, "900");
        assert_eq!(snapshot.top_artists[0].share_percent, 73);
        assert_eq!(snapshot.top_artists[0].top_track.as_deref(), Some("Track 1"));
        assert_eq!(snapshot.top_artists[1].cover_url, None);
        assert_eq!(snapshot.lossless_percent, 64);
        assert_eq!((snapshot.aura, snapshot.aura_label.as_str()), (AuraKind::Nottambulo, "Nottambulo"));
        assert!(snapshot.aura_description.contains("notte"));
    }

    #[test]
    fn the_minutes_read_as_days_hours_or_minutes() {
        assert_eq!(span_of_music(0), "0 min");
        assert_eq!(span_of_music(45), "45 min");
        assert_eq!(span_of_music(60), "1 h");
        assert_eq!(span_of_music(320), "5 h 20 min");
        assert_eq!(span_of_music(24 * 60), "1,0 giorni");
        assert_eq!(span_of_music(2_500), "1,7 giorni");
        assert_eq!(span_of_music(12 * 24 * 60 + 5), "12 giorni");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1.000");
        assert_eq!(thousands(1_234_567), "1.234.567");
    }

    #[test]
    fn the_day_chart_has_four_bars_and_the_peak_is_the_busiest_part() {
        let snapshot = WrappedSnapshot::of(1, &report());
        let parts = &snapshot.parts;
        assert_eq!(
            parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["Mattina", "Pomeriggio", "Sera", "Notte"]
        );
        assert_eq!(parts.iter().map(|p| p.share_percent).collect::<Vec<_>>(), [8, 16, 25, 50]);
        assert_eq!(parts.iter().map(|p| p.height_percent).collect::<Vec<_>>(), [16, 33, 50, 100]);
        assert_eq!(parts.iter().filter(|p| p.peak).count(), 1);
        assert!(parts[3].peak);
        assert_eq!(snapshot.peak_period, Some(DayPeriod::Night));
        assert_eq!(snapshot.peak_phrase, "di notte");
        assert_eq!((snapshot.peak_hour, snapshot.peak_hour_text.as_str()), (Some(23), "23:00"));
        assert_eq!(parts[0].hours, "06–12");
    }

    #[test]
    fn a_tie_goes_to_the_earlier_part_and_without_counts_the_peak_hour_decides() {
        let tie = TimeOfDayProfile { morning_plays: 5, evening_plays: 5, ..TimeOfDayProfile::default() };
        assert_eq!(peak_period(&tie), Some(DayPeriod::Morning));
        let hour = TimeOfDayProfile { peak_hour: Some(14), ..TimeOfDayProfile::default() };
        assert_eq!(peak_period(&hour), Some(DayPeriod::Afternoon));
        let late = TimeOfDayProfile { peak_hour: Some(30), ..TimeOfDayProfile::default() };
        assert_eq!(peak_period(&late), None);
        // A tiny part still shows a sliver of bar.
        assert_eq!(bar_percent(1, 10_000), 3);
        assert_eq!(bar_percent(0, 10), 0);
    }

    #[test]
    fn the_year_saves_as_a_named_playlist_of_its_songs() {
        let report = report();
        assert_eq!(playlist_name(&report), "Psytify Wrapped 2026");
        assert_eq!(report.playlist_tracks().len(), 2);
    }
}
