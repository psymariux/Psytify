//! Wrapped engine: aggregates local listening history (`PlayStat`, `LibraryView`, `DownloadsView`)
//! with optional server `GET /v1/me/wrapped` statistics, and exports a pure-Rust PNG poster card.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use psytify_design::identity::palette;
use psytify_design::tokens::color as design;
use uuid::Uuid;

use crate::api::Track;
use crate::api::models::{AlbumRef, ArtistRef, Licence};
use crate::api::wrapped::ServerWrapped;
use crate::artwork::CoverPixels;
use crate::error::AppError;
use crate::state::downloads::DownloadsView;
use crate::state::library::LibraryView;

/// The Wrapped season opens on this day (month, day), as the big streaming services' yearly recaps do, and
/// stays open until `SEASON_END` of the next year.
const SEASON_START: (u32, u32) = (11, 28);
/// Last day (month, day) of the season, in January of the year after the one being recapped.
const SEASON_END: (u32, u32) = (1, 15);
const POSTER_W: u32 = 900;
const POSTER_H: u32 = 1440;

/// The calendar day of `unix_secs` in UTC, as `(year, month 1..=12, day 1..=31)`. Pure (days-from-civil
/// inverse, proleptic Gregorian).
fn civil_from_unix(unix_secs: u64) -> (u32, u32, u32) {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as u32;
    (year, month, day)
}

fn today() -> (u32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    civil_from_unix(secs)
}

/// Whether `(month, day)` falls in the Wrapped season: from 28 November to 15 January. Pure.
pub fn season_contains(month: u32, day: u32) -> bool {
    (month, day) >= SEASON_START || (month, day) <= SEASON_END
}

/// The year a recap made on `(year, month, day)` is about: the year that is ending, or the one that just
/// ended while the season runs into January; outside the season, the last one that was published. Pure.
pub fn wrapped_year_on(year: u32, month: u32, day: u32) -> u32 {
    if (month, day) >= SEASON_START { year } else { year.saturating_sub(1) }
}

/// Whether the Wrapped is open today (28 November to 15 January), the same window as the big streaming
/// services' yearly recaps. The Home and the profile show its entry point only while this is `true`.
pub fn wrapped_available() -> bool {
    let (_, month, day) = today();
    season_contains(month, day)
}

/// The year today's Wrapped is about (see [`wrapped_year_on`]).
pub fn wrapped_year() -> u32 {
    let (year, month, day) = today();
    wrapped_year_on(year, month, day)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedArtist {
    pub id: Uuid,
    pub name: String,
    pub plays: u32,
    pub share_percent: u8,
    pub cover_url: Option<String>,
    pub top_track: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedTrack {
    pub track: Track,
    pub plays: u32,
    pub minutes: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ListeningAura {
    AudiofiloPuro,
    Nottambulo,
    Mattiniero,
    EsploratoreSonoro,
    FanDevoto,
    #[default]
    RitmoQuotidiano,
}

impl ListeningAura {
    pub fn label(self) -> &'static str {
        match self {
            Self::AudiofiloPuro => "Audiofilo Puro",
            Self::Nottambulo => "Nottambulo",
            Self::Mattiniero => "Mattiniero",
            Self::EsploratoreSonoro => "Esploratore Sonoro",
            Self::FanDevoto => "Fan Devoto",
            Self::RitmoQuotidiano => "Ritmo Quotidiano",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::AudiofiloPuro => "Scegli quasi sempre qualità lossless e ascolti ad alta fedeltà.",
            Self::Nottambulo => "Le tue ore d'oro iniziano quando cala la notte.",
            Self::Mattiniero => "Dai la carica alla giornata fin dalle prime ore del mattino.",
            Self::EsploratoreSonoro => "Spazi tra tantissimi artisti e generi senza mai fermarti.",
            Self::FanDevoto => "Quando trovi l'artista giusto gli dedichi il cuore del tuo ascolto.",
            Self::RitmoQuotidiano => "La musica accompagna con equilibrio ogni momento della tua giornata.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TimeOfDayProfile {
    pub peak_hour: Option<u8>,
    pub morning_plays: u32,
    pub afternoon_plays: u32,
    pub evening_plays: u32,
    pub night_plays: u32,
    pub monthly_plays: [u32; 12],
}

impl TimeOfDayProfile {
    pub fn period_label(&self) -> &'static str {
        let Some(hour) = self.peak_hour else {
            return "Tutto il giorno";
        };
        match hour {
            6..=11 => "Mattina",
            12..=17 => "Pomeriggio",
            18..=21 => "Sera",
            _ => "Notte",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WrappedReport {
    pub year: u32,
    pub total_plays: u64,
    pub total_minutes: u64,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub top_artists: Vec<WrappedArtist>,
    pub top_tracks: Vec<WrappedTrack>,
    pub lossless_percent: u8,
    pub offline_tracks: usize,
    pub offline_bytes: u64,
    pub aura: ListeningAura,
    pub time_profile: TimeOfDayProfile,
    pub synced_with_server: bool,
}

impl Default for WrappedReport {
    fn default() -> Self {
        Self {
            year: wrapped_year(),
            total_plays: 0,
            total_minutes: 0,
            unique_tracks: 0,
            unique_artists: 0,
            top_artists: Vec::new(),
            top_tracks: Vec::new(),
            lossless_percent: 0,
            offline_tracks: 0,
            offline_bytes: 0,
            aura: ListeningAura::default(),
            time_profile: TimeOfDayProfile::default(),
            synced_with_server: false,
        }
    }
}

impl WrappedReport {
    /// Returns `true` when there are no plays yet.
    pub fn is_empty(&self) -> bool {
        self.total_plays == 0 && self.top_tracks.is_empty()
    }

    /// Up to 25 top tracks ready to save as a Wrapped playlist.
    pub fn playlist_tracks(&self) -> Vec<Track> {
        self.top_tracks.iter().take(25).map(|entry| entry.track.clone()).collect()
    }
}

/// Computes a [`WrappedReport`] from local library/download state merged with optional server stats.
pub fn compute_wrapped(
    library: &LibraryView,
    downloads: &DownloadsView,
    server: Option<&ServerWrapped>,
) -> WrappedReport {
    let excluded = library.excluded_taste_ids();
    let local_stats: Vec<_> =
        library.stats.iter().filter(|s| !excluded.contains(&s.track.id)).cloned().collect();
    let local_plays: u64 = local_stats.iter().map(|s| u64::from(s.plays)).sum();
    let stat_ms: u64 =
        local_stats.iter().map(|s| s.track.duration_ms.saturating_mul(u64::from(s.plays))).sum();
    // `listened_ms` counts excluded listening too, so it only backs the total while nothing is excluded.
    let local_minutes =
        if excluded.is_empty() { library.listened_ms.max(stat_ms) / 60_000 } else { stat_ms / 60_000 };

    // Server aggregates still include excluded tracks: subtract what the local stats say they contributed.
    let mut ex_plays = 0u64;
    let mut ex_ms = 0u64;
    let mut ex_by_artist: HashMap<String, u32> = HashMap::new();
    if server.is_some() && !excluded.is_empty() {
        for stat in library.stats.iter().filter(|s| excluded.contains(&s.track.id)) {
            ex_plays = ex_plays.saturating_add(u64::from(stat.plays));
            ex_ms = ex_ms.saturating_add(stat.track.duration_ms.saturating_mul(u64::from(stat.plays)));
            let entry = ex_by_artist.entry(stat.track.artist.name.to_lowercase()).or_insert(0);
            *entry = entry.saturating_add(stat.plays);
        }
    }
    let ex_minutes = ex_ms / 60_000;

    let mut total_plays = local_plays;
    let mut total_minutes = local_minutes;
    if let Some(srv) = server {
        total_plays = total_plays.max(srv.total_plays.saturating_sub(ex_plays));
        total_minutes = total_minutes.max(srv.total_minutes.saturating_sub(ex_minutes));
    }

    // Aggregate tracks.
    let mut track_map: HashMap<Uuid, WrappedTrack> = HashMap::new();
    for stat in &local_stats {
        let minutes = u32::try_from(stat.track.duration_ms.saturating_mul(u64::from(stat.plays)) / 60_000)
            .unwrap_or(u32::MAX);
        track_map
            .insert(stat.track.id, WrappedTrack { track: stat.track.clone(), plays: stat.plays, minutes });
    }
    if let Some(srv) = server {
        for srv_track in &srv.top_tracks {
            let srv_id = srv_track.track.as_ref().map(|t| t.id).or(srv_track.id);
            if srv_id.is_some_and(|id| excluded.contains(&id)) {
                continue;
            }
            if let Some(full) = &srv_track.track {
                track_map
                    .entry(full.id)
                    .and_modify(|existing| {
                        existing.plays = existing.plays.max(srv_track.plays);
                        let srv_min = u32::try_from(
                            full.duration_ms.saturating_mul(u64::from(existing.plays)) / 60_000,
                        )
                        .unwrap_or(u32::MAX);
                        existing.minutes = existing.minutes.max(srv_min);
                    })
                    .or_insert_with(|| {
                        let minutes = u32::try_from(
                            full.duration_ms.saturating_mul(u64::from(srv_track.plays)) / 60_000,
                        )
                        .unwrap_or(u32::MAX);
                        WrappedTrack { track: full.clone(), plays: srv_track.plays, minutes }
                    });
            } else if let (Some(id), Some(title)) = (srv_track.id, srv_track.title.as_ref()) {
                let artist_name = srv_track.artist.clone().unwrap_or_else(|| "Artista".to_owned());
                let synthetic = Track {
                    id,
                    title: title.clone(),
                    track_no: None,
                    duration_ms: srv_track.duration_ms,
                    audio_format: "flac".to_owned(),
                    downloadable: false,
                    has_video: false,
                    video_ready: false,
                    artist: ArtistRef::new(Uuid::nil(), artist_name),
                    album: None::<AlbumRef>,
                    licence: Licence { kind: "owned".to_owned(), attribution: String::new() },
                    cover_url: srv_track.cover_url.clone(),
                    created_at: String::new(),
                    released_on: None,
                    original_released_on: None,
                    popularity: None,
                };
                track_map
                    .entry(id)
                    .and_modify(|existing| existing.plays = existing.plays.max(srv_track.plays))
                    .or_insert_with(|| {
                        let minutes = u32::try_from(
                            srv_track.duration_ms.saturating_mul(u64::from(srv_track.plays)) / 60_000,
                        )
                        .unwrap_or(u32::MAX);
                        WrappedTrack { track: synthetic, plays: srv_track.plays, minutes }
                    });
            }
        }
    }
    let mut top_tracks: Vec<WrappedTrack> = track_map.into_values().collect();
    top_tracks.sort_by(|a, b| b.plays.cmp(&a.plays).then_with(|| a.track.title.cmp(&b.track.title)));

    // Aggregate artists from local stats + followed/recent covers + server artists.
    struct ArtistAcc {
        id: Uuid,
        name: String,
        plays: u32,
        cover_url: Option<String>,
        top_track: Option<(String, u32)>,
    }
    let mut artist_acc: HashMap<String, ArtistAcc> = HashMap::new();
    for stat in &local_stats {
        let key = stat.track.artist.name.to_lowercase();
        let entry = artist_acc.entry(key).or_insert_with(|| ArtistAcc {
            id: stat.track.artist.id,
            name: stat.track.artist.name.clone(),
            plays: 0,
            cover_url: None,
            top_track: None,
        });
        if entry.id.is_nil() && !stat.track.artist.id.is_nil() {
            entry.id = stat.track.artist.id;
        }
        entry.plays = entry.plays.saturating_add(stat.plays);
        if entry.cover_url.is_none() {
            entry.cover_url.clone_from(&stat.track.cover_url);
        }
        let replace_top = entry.top_track.as_ref().is_none_or(|(_, best)| stat.plays > *best);
        if replace_top {
            entry.top_track = Some((stat.track.title.clone(), stat.plays));
        }
    }
    if let Some(srv) = server {
        for srv_artist in &srv.top_artists {
            let key = srv_artist.name.to_lowercase();
            let excluded_plays = ex_by_artist.get(&key).copied().unwrap_or(0);
            let srv_plays = srv_artist.plays.saturating_sub(excluded_plays);
            if excluded_plays > 0 && srv_plays == 0 {
                continue;
            }
            // The server's top track for this artist may be an excluded one; do not trust it then.
            let srv_top_track = srv_artist.top_track.clone().filter(|_| excluded_plays == 0);
            let entry = artist_acc.entry(key).or_insert_with(|| ArtistAcc {
                id: srv_artist.id.unwrap_or_else(Uuid::nil),
                name: srv_artist.name.clone(),
                plays: 0,
                cover_url: srv_artist.cover_url.clone(),
                top_track: srv_top_track.clone().map(|t| (t, srv_plays)),
            });
            if entry.id.is_nil()
                && let Some(id) = srv_artist.id
            {
                entry.id = id;
            }
            entry.plays = entry.plays.max(srv_plays);
            if entry.cover_url.is_none() {
                entry.cover_url.clone_from(&srv_artist.cover_url);
            }
            if entry.top_track.is_none()
                && let Some(title) = srv_top_track
            {
                entry.top_track = Some((title, srv_plays));
            }
        }
    }
    // Enrich missing artist covers from followed artists and recent listens.
    for acc in artist_acc.values_mut() {
        if acc.cover_url.is_none() {
            acc.cover_url = library
                .followed
                .iter()
                .find(|f| f.cover_url.is_some() && (f.id == acc.id || f.name.eq_ignore_ascii_case(&acc.name)))
                .and_then(|f| f.cover_url.clone())
                .or_else(|| {
                    library
                        .recent
                        .iter()
                        .find(|t| {
                            t.cover_url.is_some()
                                && (t.artist.id == acc.id || t.artist.name.eq_ignore_ascii_case(&acc.name))
                        })
                        .and_then(|t| t.cover_url.clone())
                });
        }
    }

    let artist_sum: u64 = artist_acc.values().map(|a| u64::from(a.plays)).sum();
    let share_denom = total_plays.max(artist_sum).max(1);
    let unique_artists_local = artist_acc.len();
    let mut top_artists: Vec<WrappedArtist> = artist_acc
        .into_values()
        .map(|acc| {
            let pct = ((u64::from(acc.plays) * 100) / share_denom).clamp(1, 100);
            WrappedArtist {
                id: acc.id,
                name: acc.name,
                plays: acc.plays,
                share_percent: if acc.plays == 0 { 0 } else { pct as u8 },
                cover_url: acc.cover_url,
                top_track: acc.top_track.map(|(t, _)| t),
            }
        })
        .collect();
    top_artists.sort_by(|a, b| b.plays.cmp(&a.plays).then_with(|| a.name.cmp(&b.name)));

    let unique_tracks_local: HashSet<Uuid> = top_tracks.iter().map(|t| t.track.id).collect();
    // Server unique counts include excluded tracks and cannot be filtered, so ignore them while excluding.
    let server_uniques = server.filter(|_| excluded.is_empty());
    let unique_tracks = unique_tracks_local.len().max(server_uniques.map_or(0, |s| s.unique_tracks as usize));
    let unique_artists = unique_artists_local.max(server_uniques.map_or(0, |s| s.unique_artists as usize));

    top_artists.truncate(10);
    top_tracks.truncate(10);

    // Lossless % across weighted plays.
    let lossless_plays: u64 = local_stats
        .iter()
        .filter(|s| is_lossless_format(&s.track.audio_format))
        .map(|s| u64::from(s.plays))
        .sum();
    let local_lossless_pct = (lossless_plays * 100).checked_div(local_plays).map(|pct| pct.min(100) as u8);
    let lossless_percent = match (local_lossless_pct, server.and_then(|s| s.lossless_percent)) {
        (Some(local), Some(srv)) => ((u16::from(local) + (srv.round().clamp(0.0, 100.0) as u16)) / 2) as u8,
        (Some(local), None) => local,
        (None, Some(srv)) => srv.round().clamp(0.0, 100.0) as u8,
        (None, None) => 0,
    };

    // Time of day profile.
    let mut time_profile = build_time_profile(&local_stats, server);
    if time_profile.peak_hour.is_none()
        && let Some(hour) = server.and_then(|s| s.peak_hour).filter(|&h| h < 24)
    {
        time_profile.peak_hour = Some(hour);
    }

    let aura = classify_aura(
        total_plays,
        unique_artists,
        lossless_percent,
        top_artists.first().map_or(0, |a| a.share_percent),
        time_profile.peak_hour,
    );

    WrappedReport {
        // The server says which year its figures cover; the local season is only the fallback.
        year: server.and_then(|s| s.year).unwrap_or_else(wrapped_year),
        total_plays,
        total_minutes,
        unique_tracks,
        unique_artists,
        top_artists,
        top_tracks,
        lossless_percent,
        offline_tracks: downloads.saved.len(),
        offline_bytes: downloads.used_bytes,
        aura,
        time_profile,
        synced_with_server: server.is_some(),
    }
}

fn is_lossless_format(format: &str) -> bool {
    matches!(format.trim().to_ascii_lowercase().as_str(), "flac" | "wav" | "alac" | "aiff")
}

fn build_time_profile(stats: &[crate::config::PlayStat], server: Option<&ServerWrapped>) -> TimeOfDayProfile {
    let mut profile = TimeOfDayProfile::default();
    let mut hour_counts = [0u32; 24];
    for stat in stats {
        if stat.last_played == 0 {
            continue;
        }
        let hour = ((stat.last_played % 86_400) / 3600) as usize;
        hour_counts[hour] = hour_counts[hour].saturating_add(stat.plays);
        match hour {
            6..=11 => profile.morning_plays = profile.morning_plays.saturating_add(stat.plays),
            12..=17 => profile.afternoon_plays = profile.afternoon_plays.saturating_add(stat.plays),
            18..=21 => profile.evening_plays = profile.evening_plays.saturating_add(stat.plays),
            _ => profile.night_plays = profile.night_plays.saturating_add(stat.plays),
        }
        // Approximate month (0..11) from Unix timestamp when server monthly_plays is absent.
        let days = stat.last_played / 86_400;
        let month = ((days % 365) / 31).min(11) as usize;
        profile.monthly_plays[month] = profile.monthly_plays[month].saturating_add(stat.plays);
    }
    if let Some(srv) = server {
        if let Some(hour) = srv.peak_hour.filter(|&h| h < 24) {
            profile.peak_hour = Some(hour);
        }
        if !srv.monthly_plays.is_empty() {
            for (ix, count) in srv.monthly_plays.iter().take(12).enumerate() {
                profile.monthly_plays[ix] = *count;
            }
        }
    }
    if profile.peak_hour.is_none() {
        profile.peak_hour = hour_counts
            .iter()
            .enumerate()
            .filter(|&(_, c)| *c > 0)
            .max_by_key(|&(_, c)| c)
            .map(|(h, _)| h as u8);
    }
    profile
}

fn classify_aura(
    total_plays: u64,
    unique_artists: usize,
    lossless_percent: u8,
    top_share: u8,
    peak_hour: Option<u8>,
) -> ListeningAura {
    if total_plays == 0 {
        return ListeningAura::RitmoQuotidiano;
    }
    if top_share >= 35 && unique_artists >= 2 {
        ListeningAura::FanDevoto
    } else if lossless_percent >= 70 && total_plays >= 5 {
        ListeningAura::AudiofiloPuro
    } else if peak_hour.is_some_and(|h| h >= 22 || h <= 5) {
        ListeningAura::Nottambulo
    } else if peak_hour.is_some_and(|h| (6..=11).contains(&h)) {
        ListeningAura::Mattiniero
    } else if unique_artists >= 8 {
        ListeningAura::EsploratoreSonoro
    } else {
        ListeningAura::RitmoQuotidiano
    }
}

/// The artwork the poster can show: the top artist's portrait and the covers of the top tracks, in the same
/// order as the report. Every piece is optional (a cover that did not load leaves a quiet placeholder).
#[derive(Clone, Default)]
pub struct PosterArt {
    pub artist: Option<CoverPixels>,
    pub tracks: Vec<Option<CoverPixels>>,
}

/// Renders the summary poster of `report` without artwork (see [`render_wrapped_poster_with`]).
pub fn render_wrapped_poster(report: &WrappedReport) -> Result<Vec<u8>, AppError> {
    render_wrapped_poster_with(report, &PosterArt::default())
}

/// Renders the PNG summary poster of `report` in pure Rust, laid out like the story's last slide: the top
/// artist's portrait and name, the minutes, the top 5 artists and songs side by side, the aura at the foot.
/// Flat identity colours (`identity::palette`), no gradient and no glow; the only colour that is not a token
/// is the artwork's own.
pub fn render_wrapped_poster_with(report: &WrappedReport, art: &PosterArt) -> Result<Vec<u8>, AppError> {
    let ink = |c: design::Rgba| {
        let [r, g, b, a] = c.bytes();
        Rgba([r, g, b, a])
    };
    let ground = ink(palette::BACKGROUND);
    let surface = ink(palette::SURFACE);
    let raised = ink(palette::SURFACE_ELEVATED);
    let text = ink(palette::TEXT_PRIMARY);
    let muted = ink(palette::TEXT_SECONDARY);
    let line = ink(palette::BORDER);
    let accent = ink(palette::ACCENT_WARM);

    let mut img = RgbaImage::from_pixel(POSTER_W, POSTER_H, ground);
    let margin = 64i32;
    let inner_w = POSTER_W as i32 - 2 * margin;

    // Header: the edition and the aura.
    draw_text(&mut img, margin, 64, 3, &format!("PSYTIFY WRAPPED {}", report.year), accent);
    let aura_label = report.aura.label().to_uppercase();
    let aura_w = text_width(&aura_label, 2);
    draw_text(&mut img, POSTER_W as i32 - margin - aura_w, 70, 2, &aura_label, muted);
    draw_rect(&mut img, margin, 108, inner_w as u32, 1, line);

    // Top artist: portrait on the left, the name and what it was on the right.
    let portrait = 320u32;
    let (px, py) = (margin, 148i32);
    draw_cover(&mut img, px, py, portrait, art.artist.as_ref(), raised, muted);
    let tx = px + portrait as i32 + 40;
    let col_w = POSTER_W as i32 - margin - tx;
    draw_text(&mut img, tx, py + 8, 2, "ARTISTA N.1", muted);
    let name = report.top_artists.first().map_or("-", |a| a.name.as_str());
    let name_scale = 5;
    let chars = (col_w / (6 * name_scale)).max(4) as usize;
    draw_text(&mut img, tx, py + 44, name_scale, &truncate_ascii(name, chars), text);
    if let Some(artist) = report.top_artists.first() {
        draw_text(&mut img, tx, py + 112, 2, &format!("{} ASCOLTI", artist.plays), muted);
        draw_text(&mut img, tx, py + 142, 2, &format!("{}% DEL TUO ANNO", artist.share_percent), muted);
    }
    // The minutes, the one big number of the poster.
    draw_text(&mut img, tx, py + 206, 2, "HAI ASCOLTATO", muted);
    draw_text(&mut img, tx, py + 238, 7, &report.total_minutes.to_string(), text);
    draw_text(&mut img, tx, py + 296, 2, "MINUTI DI MUSICA", accent);

    // The two lists, side by side on one card.
    let card = PosterBox { x: margin as u32 - 8, y: 524, w: inner_w as u32 + 16, h: 656, r: 20 };
    draw_rounded_rect(&mut img, card, surface, line);
    let col_a = margin + 24;
    let col_b = POSTER_W as i32 / 2 + 8;
    draw_text(&mut img, col_a, 560, 2, "TOP 5 ARTISTI", accent);
    draw_text(&mut img, col_b, 560, 2, "TOP 5 BRANI", accent);
    draw_rect(&mut img, POSTER_W as i32 / 2 - 8, 556, 1, 580, line);
    let row_h = 108;
    for (ix, artist) in report.top_artists.iter().take(5).enumerate() {
        let y = 612 + ix as i32 * row_h;
        draw_text(&mut img, col_a, y + 6, 3, &format!("{:02}", ix + 1), if ix == 0 { accent } else { muted });
        draw_text(&mut img, col_a + 64, y, 2, &truncate_ascii(&artist.name, 17), text);
        draw_text(&mut img, col_a + 64, y + 30, 2, &format!("{} ASCOLTI", artist.plays), muted);
    }
    if report.top_artists.is_empty() {
        draw_text(&mut img, col_a, 620, 2, "ANCORA NESSUN ASCOLTO", muted);
    }
    for (ix, item) in report.top_tracks.iter().take(5).enumerate() {
        let y = 604 + ix as i32 * row_h;
        let cover = art.tracks.get(ix).and_then(Option::as_ref);
        draw_cover(&mut img, col_b, y, 72, cover, raised, muted);
        draw_text(&mut img, col_b + 88, y + 6, 2, &truncate_ascii(&item.track.title, 17), text);
        draw_text(&mut img, col_b + 88, y + 36, 2, &truncate_ascii(&item.track.artist.name, 17), muted);
        draw_text(&mut img, col_b + 88, y + 62, 2, &format!("{} ASCOLTI", item.plays), accent);
    }
    if report.top_tracks.is_empty() {
        draw_text(&mut img, col_b, 620, 2, "ANCORA NESSUN ASCOLTO", muted);
    }

    // Foot: what the year added up to, and the mark.
    draw_text(&mut img, margin, 1232, 2, "ASCOLTI", muted);
    draw_text(&mut img, margin, 1262, 4, &report.total_plays.to_string(), text);
    draw_text(&mut img, margin + 280, 1232, 2, "BRANI", muted);
    draw_text(&mut img, margin + 280, 1262, 4, &report.unique_tracks.to_string(), text);
    draw_text(&mut img, margin + 520, 1232, 2, "ARTISTI", muted);
    draw_text(&mut img, margin + 520, 1262, 4, &report.unique_artists.to_string(), text);
    draw_rect(&mut img, margin, 1352, inner_w as u32, 1, line);
    draw_text(&mut img, margin, 1384, 2, "PSYTIFY", text);
    let lossless = format!("{}% LOSSLESS", report.lossless_percent);
    draw_text(&mut img, POSTER_W as i32 - margin - text_width(&lossless, 2), 1384, 2, &lossless, muted);

    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|err| AppError::Io(err.to_string()))?;
    Ok(png)
}

/// Width in pixels of `text` drawn by [`draw_text`] at `scale`.
fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().count() as i32 * 6 * scale - scale
}

/// A `side` px square at (`x`, `y`): the cover scaled to fit, or a quiet `fill` square with a hairline-weight
/// initial mark when there is none.
fn draw_cover(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    side: u32,
    cover: Option<&CoverPixels>,
    fill: Rgba<u8>,
    mark: Rgba<u8>,
) {
    let scaled = cover.and_then(|pixels| {
        let source = RgbaImage::from_raw(pixels.side, pixels.side, pixels.rgba.to_vec())?;
        Some(image::imageops::resize(&source, side, side, image::imageops::FilterType::Triangle))
    });
    match scaled {
        Some(cover) => {
            for (cx, cy, pixel) in cover.enumerate_pixels() {
                let (gx, gy) = (x + cx as i32, y + cy as i32);
                if gx >= 0 && gy >= 0 && (gx as u32) < img.width() && (gy as u32) < img.height() {
                    img.put_pixel(gx as u32, gy as u32, Rgba([pixel.0[0], pixel.0[1], pixel.0[2], 255]));
                }
            }
        }
        None => {
            draw_rect(img, x, y, side, side, fill);
            // A music-note-free placeholder: a centred dash, so nothing is invented.
            let dash = (side / 4).max(4);
            draw_rect(img, x + ((side - dash) / 2) as i32, y + (side / 2) as i32, dash, 2, mark);
        }
    }
}

fn truncate_ascii(text: &str, max_chars: usize) -> String {
    let upper = text.to_uppercase();
    let count = upper.chars().count();
    if count <= max_chars {
        upper
    } else {
        let mut out: String = upper.chars().take(max_chars.saturating_sub(2)).collect();
        out.push_str("..");
        out
    }
}

fn draw_rect(img: &mut RgbaImage, x: i32, y: i32, w: u32, h: u32, color: Rgba<u8>) {
    let x0 = x.max(0) as u32;
    let y0 = y.max(0) as u32;
    let x1 = x0.saturating_add(w).min(img.width());
    let y1 = y0.saturating_add(h).min(img.height());
    for py in y0..y1 {
        for px in x0..x1 {
            img.put_pixel(px, py, color);
        }
    }
}

struct PosterBox {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    r: u32,
}

fn draw_rounded_rect(img: &mut RgbaImage, rect: PosterBox, fill: Rgba<u8>, border: Rgba<u8>) {
    let PosterBox { x, y, w, h, r } = rect;
    let r = r.min(w / 2).min(h / 2) as i32;
    for py in 0..h {
        for px in 0..w {
            let ix = px as i32;
            let iy = py as i32;
            let wi = w as i32;
            let hi = h as i32;
            let dx = if ix < r {
                r - ix
            } else if ix >= wi - r {
                ix - (wi - r - 1)
            } else {
                0
            };
            let dy = if iy < r {
                r - iy
            } else if iy >= hi - r {
                iy - (hi - r - 1)
            } else {
                0
            };
            let dist_sq = dx * dx + dy * dy;
            if dist_sq <= r * r {
                let is_border =
                    px == 0 || py == 0 || px == w - 1 || py == h - 1 || dist_sq >= (r - 1) * (r - 1);
                let gx = x + px;
                let gy = y + py;
                if gx < img.width() && gy < img.height() {
                    img.put_pixel(gx, gy, if is_border { border } else { fill });
                }
            }
        }
    }
}

fn draw_text(img: &mut RgbaImage, x: i32, y: i32, scale: i32, text: &str, color: Rgba<u8>) {
    let mut cursor_x = x;
    for ch in text.chars() {
        let glyph = glyph_5x7(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    draw_rect(
                        img,
                        cursor_x + col * scale,
                        y + (row as i32) * scale,
                        scale as u32,
                        scale as u32,
                        color,
                    );
                }
            }
        }
        cursor_x += 6 * scale;
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    let ch = match ch {
        'à' | 'á' | 'À' | 'Á' => 'A',
        'è' | 'é' | 'È' | 'É' => 'E',
        'ì' | 'í' | 'Ì' | 'Í' => 'I',
        'ò' | 'ó' | 'Ò' | 'Ó' => 'O',
        'ù' | 'ú' | 'Ù' | 'Ú' => 'U',
        other => other.to_ascii_uppercase(),
    };
    match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b00100, 0b01000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        ' ' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
        _ => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_dates_come_out_of_unix_seconds() {
        assert_eq!(super::civil_from_unix(0), (1970, 1, 1));
        assert_eq!(super::civil_from_unix(951_782_400), (2000, 2, 29));
        assert_eq!(super::civil_from_unix(1_796_083_200), (2026, 12, 1));
        assert_eq!(super::civil_from_unix(1_798_761_600), (2027, 1, 1));
    }

    #[test]
    fn the_season_runs_from_28_november_to_15_january() {
        assert!(!super::season_contains(11, 27));
        assert!(super::season_contains(11, 28));
        assert!(super::season_contains(12, 31));
        assert!(super::season_contains(1, 1));
        assert!(super::season_contains(1, 15));
        assert!(!super::season_contains(1, 16));
        assert!(!super::season_contains(7, 4));
    }

    #[test]
    fn the_wrapped_year_is_the_one_that_is_ending_or_just_ended() {
        assert_eq!(super::wrapped_year_on(2026, 12, 16), 2026);
        assert_eq!(super::wrapped_year_on(2026, 11, 28), 2026);
        assert_eq!(super::wrapped_year_on(2027, 1, 10), 2026);
        // Off season: the last published one.
        assert_eq!(super::wrapped_year_on(2027, 6, 1), 2026);
        assert_eq!(super::wrapped_year_on(2026, 11, 27), 2025);
    }

    use super::*;
    use crate::api::models::fixtures::track;
    use crate::api::wrapped::{ServerWrappedArtist, ServerWrappedTrack};
    use crate::config::taste::{FollowedArtist, PlayStat};
    use crate::offline::SavedTrack;
    use std::path::PathBuf;

    #[test]
    fn the_report_carries_the_year_the_server_figures_cover() {
        let server = ServerWrapped { year: Some(2031), ..ServerWrapped::default() };
        let report = compute_wrapped(&LibraryView::default(), &DownloadsView::default(), Some(&server));
        assert_eq!(report.year, 2031);
        let local = compute_wrapped(&LibraryView::default(), &DownloadsView::default(), None);
        assert_eq!(local.year, super::wrapped_year());
    }

    #[test]
    fn empty_wrapped_renders_valid_png_poster() {
        let report = compute_wrapped(&LibraryView::default(), &DownloadsView::default(), None);
        assert!(report.is_empty());
        assert_eq!(report.aura, ListeningAura::RitmoQuotidiano);
        let png = render_wrapped_poster(&report).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn wrapped_computes_stats_merges_server_and_renders_poster() {
        let mut t1 = track(1);
        t1.audio_format = "flac".into();
        t1.duration_ms = 240_000;
        t1.cover_url = Some("https://cdn.example/c1.jpg".into());
        let mut t2 = track(2);
        t2.audio_format = "flac".into();
        t2.duration_ms = 180_000;

        let library = LibraryView {
            stats: vec![
                PlayStat { track: t1.clone(), plays: 8, last_played: 1_700_000_000 + 23 * 3600 },
                PlayStat { track: t2.clone(), plays: 2, last_played: 1_700_000_000 + 23 * 3600 },
            ]
            .into(),
            listened_ms: 50 * 60_000,
            followed: vec![FollowedArtist {
                id: t2.artist.id,
                name: t2.artist.name.clone(),
                cover_url: Some("https://cdn.example/a2.jpg".into()),
            }]
            .into(),
            ..LibraryView::default()
        };

        let downloads = DownloadsView {
            saved: vec![SavedTrack {
                track: t1.clone(),
                path: PathBuf::from("t1.flac"),
                format: "flac".into(),
                quality: None,
                size: 12_345,
                sha256: "abc".into(),
            }]
            .into(),
            used_bytes: 12_345,
            ..DownloadsView::default()
        };

        let server = ServerWrapped {
            year: Some(2026),
            total_plays: 15,
            total_minutes: 62,
            unique_tracks: 5,
            unique_artists: 3,
            top_artists: vec![ServerWrappedArtist {
                id: Some(t1.artist.id),
                name: t1.artist.name.clone(),
                plays: 10,
                minutes: 40,
                cover_url: None,
                top_track: Some(t1.title.clone()),
            }],
            top_tracks: vec![ServerWrappedTrack {
                track: Some(t1.clone()),
                id: None,
                title: None,
                artist: None,
                plays: 9,
                duration_ms: t1.duration_ms,
                cover_url: None,
            }],
            lossless_percent: Some(100.0),
            peak_hour: Some(23),
            monthly_plays: vec![1, 2, 3, 4],
        };

        let report = compute_wrapped(&library, &downloads, Some(&server));
        assert!(!report.is_empty());
        assert_eq!(report.total_plays, 15);
        assert_eq!(report.total_minutes, 62);
        assert_eq!(report.lossless_percent, 100);
        assert_eq!(report.offline_tracks, 1);
        assert_eq!(report.top_tracks[0].plays, 9);
        assert_eq!(report.top_artists[0].plays, 10);
        assert_eq!(report.top_artists[1].cover_url.as_deref(), Some("https://cdn.example/a2.jpg"));
        assert_eq!(report.time_profile.peak_hour, Some(23));
        assert!(report.synced_with_server);

        let png = render_wrapped_poster(&report).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

        // With artwork the poster has the same size and carries the portrait's pixels.
        let side = 8u32;
        let portrait =
            CoverPixels { side, rgba: vec![200u8; (side * side * 4) as usize].into(), tint: [200, 200, 200] };
        let art = PosterArt { artist: Some(portrait), tracks: vec![None, None] };
        let png = render_wrapped_poster_with(&report, &art).unwrap();
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((decoded.width(), decoded.height()), (POSTER_W, POSTER_H));
        assert_eq!(decoded.get_pixel(64 + 160, 148 + 160).0, [200, 200, 200, 255]);
    }

    #[test]
    fn wrapped_excludes_marked_tracks_and_excluded_playlists() {
        let t1 = track(1);
        let t2 = track(2);
        let t3 = track(3);
        let playlist = crate::config::Playlist::new("Noise", vec![t2.clone()]);
        let library = LibraryView {
            playlists: vec![playlist.clone()].into(),
            excluded_taste_tracks: vec![t1.id].into(),
            excluded_taste_playlists: vec![playlist.id].into(),
            stats: vec![
                PlayStat { track: t1.clone(), plays: 50, last_played: 1_700_000_000 + 3600 },
                PlayStat { track: t2.clone(), plays: 20, last_played: 1_700_000_000 + 3600 },
                PlayStat { track: t3.clone(), plays: 3, last_played: 1_700_000_000 + 10 * 3600 },
            ]
            .into(),
            ..LibraryView::default()
        };
        let report = compute_wrapped(&library, &DownloadsView::default(), None);
        assert_eq!(report.total_plays, 3);
        assert_eq!(report.unique_tracks, 1);
        assert_eq!(report.unique_artists, 1);
        assert_eq!(report.top_tracks.len(), 1);
        assert_eq!(report.top_tracks[0].track.id, t3.id);
        assert_eq!(report.top_artists.len(), 1);
        assert_eq!(report.top_artists[0].id, t3.artist.id);
    }

    #[test]
    fn wrapped_signed_in_does_not_readd_excluded_plays_from_server() {
        let mut t1 = track(1);
        t1.duration_ms = 60_000;
        let mut t3 = track(3);
        t3.duration_ms = 60_000;
        let library = LibraryView {
            excluded_taste_tracks: vec![t1.id].into(),
            stats: vec![
                PlayStat { track: t1.clone(), plays: 50, last_played: 1_700_000_000 + 3600 },
                PlayStat { track: t3.clone(), plays: 3, last_played: 1_700_000_000 + 10 * 3600 },
            ]
            .into(),
            // Total listening includes the excluded track and must not feed Wrapped.
            listened_ms: 53 * 60_000,
            ..LibraryView::default()
        };
        // Server aggregates include the excluded track's 50 plays / 50 minutes.
        let server = ServerWrapped {
            year: Some(2026),
            total_plays: 53,
            total_minutes: 53,
            unique_tracks: 2,
            unique_artists: 2,
            top_artists: vec![
                ServerWrappedArtist {
                    id: Some(t1.artist.id),
                    name: t1.artist.name.clone(),
                    plays: 50,
                    minutes: 50,
                    cover_url: None,
                    top_track: Some(t1.title.clone()),
                },
                ServerWrappedArtist {
                    id: Some(t3.artist.id),
                    name: t3.artist.name.clone(),
                    plays: 3,
                    minutes: 3,
                    cover_url: None,
                    top_track: Some(t3.title.clone()),
                },
            ],
            top_tracks: vec![ServerWrappedTrack {
                track: Some(t1.clone()),
                id: None,
                title: None,
                artist: None,
                plays: 50,
                duration_ms: t1.duration_ms,
                cover_url: None,
            }],
            lossless_percent: None,
            peak_hour: None,
            monthly_plays: Vec::new(),
        };
        let report = compute_wrapped(&library, &DownloadsView::default(), Some(&server));
        assert_eq!(report.total_plays, 3);
        assert_eq!(report.total_minutes, 3);
        assert_eq!(report.unique_tracks, 1);
        assert_eq!(report.unique_artists, 1);
        assert_eq!(report.top_tracks.len(), 1);
        assert_eq!(report.top_tracks[0].track.id, t3.id);
        assert_eq!(report.top_artists.len(), 1);
        assert_eq!(report.top_artists[0].id, t3.artist.id);
        assert_eq!(report.top_artists[0].plays, 3);
    }

    #[test]
    fn wrapped_signed_in_keeps_server_plays_beyond_the_excluded_ones() {
        let mut t1 = track(1);
        t1.duration_ms = 60_000;
        let library = LibraryView {
            excluded_taste_tracks: vec![t1.id].into(),
            stats: vec![PlayStat { track: t1.clone(), plays: 10, last_played: 1_700_000_000 }].into(),
            ..LibraryView::default()
        };
        // 25 server plays on the artist, 10 of them on the excluded track.
        let server = ServerWrapped {
            year: Some(2026),
            total_plays: 25,
            total_minutes: 25,
            unique_tracks: 4,
            unique_artists: 1,
            top_artists: vec![ServerWrappedArtist {
                id: Some(t1.artist.id),
                name: t1.artist.name.clone(),
                plays: 25,
                minutes: 25,
                cover_url: None,
                top_track: Some(t1.title.clone()),
            }],
            top_tracks: Vec::new(),
            lossless_percent: None,
            peak_hour: None,
            monthly_plays: Vec::new(),
        };
        let report = compute_wrapped(&library, &DownloadsView::default(), Some(&server));
        assert_eq!(report.total_plays, 15);
        assert_eq!(report.total_minutes, 15);
        assert_eq!(report.top_artists.len(), 1);
        assert_eq!(report.top_artists[0].plays, 15);
        assert_eq!(report.top_artists[0].top_track, None);
    }

    #[test]
    fn wrapped_minutes_ignore_total_listening_while_excluding() {
        let mut t1 = track(1);
        t1.duration_ms = 60_000;
        let mut t3 = track(3);
        t3.duration_ms = 120_000;
        let base = LibraryView {
            stats: vec![
                PlayStat { track: t1.clone(), plays: 30, last_played: 1_700_000_000 },
                PlayStat { track: t3.clone(), plays: 2, last_played: 1_700_000_000 },
            ]
            .into(),
            listened_ms: 100 * 60_000,
            ..LibraryView::default()
        };
        let all = compute_wrapped(&base, &DownloadsView::default(), None);
        assert_eq!(all.total_minutes, 100);
        let excluding = LibraryView { excluded_taste_tracks: vec![t1.id].into(), ..base };
        let report = compute_wrapped(&excluding, &DownloadsView::default(), None);
        assert_eq!(report.total_minutes, 4);
    }
}
