//! Wrapped engine: aggregates local listening history (`PlayStat`, `LibraryView`, `DownloadsView`)
//! with optional server `GET /v1/me/wrapped` statistics, and exports a pure-Rust PNG poster card.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use uuid::Uuid;

use crate::api::Track;
use crate::api::models::{AlbumRef, ArtistRef, Licence};
use crate::api::wrapped::ServerWrapped;
use crate::error::AppError;
use crate::state::downloads::DownloadsView;
use crate::state::library::LibraryView;

const WRAPPED_YEAR: u32 = 2026;
const POSTER_W: u32 = 900;
const POSTER_H: u32 = 1440;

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
            year: WRAPPED_YEAR,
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
    let local_plays: u64 = library.stats.iter().map(|s| u64::from(s.plays)).sum();
    let stat_ms: u64 =
        library.stats.iter().map(|s| s.track.duration_ms.saturating_mul(u64::from(s.plays))).sum();
    let local_minutes = library.listened_ms.max(stat_ms) / 60_000;

    let mut total_plays = local_plays;
    let mut total_minutes = local_minutes;
    if let Some(srv) = server {
        total_plays = total_plays.max(srv.total_plays);
        total_minutes = total_minutes.max(srv.total_minutes);
    }

    // Aggregate tracks.
    let mut track_map: HashMap<Uuid, WrappedTrack> = HashMap::new();
    for stat in library.stats.iter() {
        let minutes = u32::try_from(stat.track.duration_ms.saturating_mul(u64::from(stat.plays)) / 60_000)
            .unwrap_or(u32::MAX);
        track_map
            .insert(stat.track.id, WrappedTrack { track: stat.track.clone(), plays: stat.plays, minutes });
    }
    if let Some(srv) = server {
        for srv_track in &srv.top_tracks {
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
    for stat in library.stats.iter() {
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
            let entry = artist_acc.entry(key).or_insert_with(|| ArtistAcc {
                id: srv_artist.id.unwrap_or_else(Uuid::nil),
                name: srv_artist.name.clone(),
                plays: 0,
                cover_url: srv_artist.cover_url.clone(),
                top_track: srv_artist.top_track.clone().map(|t| (t, srv_artist.plays)),
            });
            if entry.id.is_nil()
                && let Some(id) = srv_artist.id
            {
                entry.id = id;
            }
            entry.plays = entry.plays.max(srv_artist.plays);
            if entry.cover_url.is_none() {
                entry.cover_url.clone_from(&srv_artist.cover_url);
            }
            if entry.top_track.is_none()
                && let Some(title) = &srv_artist.top_track
            {
                entry.top_track = Some((title.clone(), srv_artist.plays));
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
    let unique_tracks = unique_tracks_local.len().max(server.map_or(0, |s| s.unique_tracks as usize));
    let unique_artists = unique_artists_local.max(server.map_or(0, |s| s.unique_artists as usize));

    top_artists.truncate(10);
    top_tracks.truncate(10);

    // Lossless % across weighted plays.
    let lossless_plays: u64 = library
        .stats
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
    let mut time_profile = build_time_profile(library, server);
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
        year: WRAPPED_YEAR,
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

fn build_time_profile(library: &LibraryView, server: Option<&ServerWrapped>) -> TimeOfDayProfile {
    let mut profile = TimeOfDayProfile::default();
    let mut hour_counts = [0u32; 24];
    for stat in library.stats.iter() {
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

/// Renders a crisp Moonlit Espresso PNG summary poster card of `report` in pure Rust.
pub fn render_wrapped_poster(report: &WrappedReport) -> Result<Vec<u8>, AppError> {
    let mut img = RgbaImage::new(POSTER_W, POSTER_H);

    // Background vertical gradient: deep espresso #0E0D11 -> #1A1614.
    for y in 0..POSTER_H {
        let t = y as f32 / POSTER_H as f32;
        let r = (14.0 + t * 12.0) as u8;
        let g = (13.0 + t * 9.0) as u8;
        let b = (17.0 + t * 4.0) as u8;
        for x in 0..POSTER_W {
            img.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }

    // Subtle warm amber glow at top-right.
    draw_glow(&mut img, 760, 140, 320, [229, 169, 82], 38);
    draw_glow(&mut img, 140, 1280, 280, [196, 125, 62], 24);

    let gold = Rgba([229, 169, 82, 255]);
    let cream = Rgba([244, 239, 230, 255]);
    let muted = Rgba([170, 160, 148, 255]);
    let card_bg = Rgba([28, 25, 24, 240]);
    let card_border = Rgba([62, 54, 48, 255]);
    let bar_bg = Rgba([46, 41, 38, 255]);

    // Header
    draw_text(&mut img, 64, 68, 4, &format!("PSYTIFY WRAPPED {}", report.year), gold);
    draw_text(&mut img, 64, 114, 3, "IL TUO ANNO IN MUSICA", cream);

    // Hero stats card
    draw_rounded_rect(
        &mut img,
        PosterBox { x: 56, y: 176, w: POSTER_W - 112, h: 196, r: 22 },
        card_bg,
        card_border,
    );
    draw_text(&mut img, 88, 206, 6, &format!("{} MINUTI", report.total_minutes), cream);
    draw_text(
        &mut img,
        88,
        266,
        3,
        &format!(
            "{} ASCOLTI  |  {} BRANI  |  {} ARTISTI",
            report.total_plays, report.unique_tracks, report.unique_artists
        ),
        muted,
    );
    draw_text(
        &mut img,
        88,
        312,
        3,
        &format!("AURA: {}  |  {}% LOSSLESS", report.aura.label().to_uppercase(), report.lossless_percent),
        gold,
    );

    // Top 5 Artists card
    draw_rounded_rect(
        &mut img,
        PosterBox { x: 56, y: 404, w: POSTER_W - 112, h: 430, r: 22 },
        card_bg,
        card_border,
    );
    draw_text(&mut img, 88, 436, 3, "TOP 5 ARTISTI", gold);
    let max_artist_plays = report.top_artists.first().map_or(1, |a| a.plays.max(1));
    for (ix, artist) in report.top_artists.iter().take(5).enumerate() {
        let row_y = 492 + (ix as i32) * 64;
        let label = format!("{}. {}", ix + 1, truncate_ascii(&artist.name, 22));
        draw_text(&mut img, 88, row_y, 3, &label, cream);
        let plays = format!("{} PLAY", artist.plays);
        draw_text(&mut img, 660, row_y, 3, &plays, muted);

        let bar_w = 500u32;
        let fill =
            ((u64::from(artist.plays) * u64::from(bar_w)) / u64::from(max_artist_plays)).max(18) as u32;
        draw_rect(&mut img, 88, row_y + 28, bar_w, 10, bar_bg);
        draw_rect(&mut img, 88, row_y + 28, fill.min(bar_w), 10, gold);
    }
    if report.top_artists.is_empty() {
        draw_text(&mut img, 88, 520, 3, "ASCOLTA QUALCHE BRANO PER INIZIARE", muted);
    }

    // Top 5 Tracks card
    draw_rounded_rect(
        &mut img,
        PosterBox { x: 56, y: 864, w: POSTER_W - 112, h: 430, r: 22 },
        card_bg,
        card_border,
    );
    draw_text(&mut img, 88, 896, 3, "TOP 5 BRANI", gold);
    for (ix, item) in report.top_tracks.iter().take(5).enumerate() {
        let row_y = 952 + (ix as i32) * 64;
        let title = format!("{}. {}", ix + 1, truncate_ascii(&item.track.title, 26));
        let sub = truncate_ascii(&item.track.artist.name, 28);
        draw_text(&mut img, 88, row_y, 3, &title, cream);
        draw_text(&mut img, 120, row_y + 26, 2, &sub, muted);
        draw_text(&mut img, 690, row_y + 4, 3, &format!("{}X", item.plays), gold);
    }
    if report.top_tracks.is_empty() {
        draw_text(&mut img, 88, 980, 3, "NESSUN BRANO ANCORA ASCOLTATO", muted);
    }

    // Footer
    draw_text(&mut img, 64, 1344, 3, "PSYTIFY  -  HIGH FIDELITY STREAMING", muted);
    draw_text(&mut img, 64, 1380, 2, "MUSIC.PSYMARIUX.DEV", gold);

    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|err| AppError::Io(err.to_string()))?;
    Ok(png)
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

fn draw_glow(img: &mut RgbaImage, cx: i32, cy: i32, radius: i32, rgb: [u8; 3], peak_alpha: u8) {
    let r2 = f32::from((radius * radius).max(1) as u16);
    let _ = r2;
    let rad_sq = f64::from(radius) * f64::from(radius);
    let min_x = (cx - radius).max(0) as u32;
    let max_x = (cx + radius).min(img.width() as i32 - 1) as u32;
    let min_y = (cy - radius).max(0) as u32;
    let max_y = (cy + radius).min(img.height() as i32 - 1) as u32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = f64::from(x as i32 - cx);
            let dy = f64::from(y as i32 - cy);
            let d2 = dx * dx + dy * dy;
            if d2 < rad_sq {
                let falloff = 1.0 - (d2 / rad_sq);
                let alpha = (falloff * falloff * f64::from(peak_alpha)) / 255.0;
                let dst = img.get_pixel_mut(x, y);
                dst.0[0] = ((1.0 - alpha) * f64::from(dst.0[0]) + alpha * f64::from(rgb[0])) as u8;
                dst.0[1] = ((1.0 - alpha) * f64::from(dst.0[1]) + alpha * f64::from(rgb[1])) as u8;
                dst.0[2] = ((1.0 - alpha) * f64::from(dst.0[2]) + alpha * f64::from(rgb[2])) as u8;
            }
        }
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
    use super::*;
    use crate::api::models::fixtures::track;
    use crate::api::wrapped::{ServerWrappedArtist, ServerWrappedTrack};
    use crate::config::taste::{FollowedArtist, PlayStat};
    use crate::offline::SavedTrack;
    use std::path::PathBuf;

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
    }
}
