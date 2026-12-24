//! «Psytify Wrapped» (`Page::Wrapped`, Expressive intensity, D-039, redone in D-042): the year in listening as
//! a full-canvas story of nine slides, structured like the streaming services' yearly stories and drawn in
//! Psytify's own identity (Geist Sans statements at a large scale, Geist Mono numbers, Phosphor icons only).
//!
//! Chrome: segmented progress bars that fill over `SLIDE_DURATION` (paused by Space, by the pointer over the
//! chrome and by reduced motion), the left and right halves of the canvas go back and forth, `←` `→` `Space`
//! `Esc` on the keyboard, a pause and a mute button and a close button. While the story is open `Shell` hides
//! the sidebar, the deck and the player bar (`PageEvent::Close` brings them back).
//!
//! Slides: intro, minutes, time of day, top artist, top 5 artists, top song, top 5 songs, aura, summary. Every
//! slide lies on a flat *colour field* taken from one of the year's covers (the top artist's, the top song's,
//! the next ones: `md::swatches`, darkened until `text-primary` has 6.5:1 on it); the numbers and the one idea of
//! the slide are set in that cover's bright colour. That is artwork colour on a listening surface, which the
//! Constitution allows (D-015, D-017); the summary slide's page is neutral and only its card carries a colour.
//! On entering a slide its elements rise and fade in one after the other, `STAGGER` apart (an eased 280 ms
//! `PANEL` move each); under reduced motion everything is there at once. The top-5 slides are big ranked rows
//! with covers and a share bar. An empty report is one calm slide.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, relative,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::snapshot::{ListeningAura, PlaybackView, TimeOfDayProfile, WrappedReport};
use psytify_core::wrapped::{PosterArt, render_wrapped_poster_with};
use psytify_design::identity;
use psytify_design::identity::palette;
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S7, S8};
use psytify_design::identity::typography::{BODY, DISPLAY, METADATA, NUMERIC};
use psytify_design::sprite;
use psytify_design::tokens::motion::ease_out;
use uuid::Uuid;

use super::PageEvent;
use super::track_list::now_playing;
use crate::actions::TogglePlay;
use crate::components::button::Button;
use crate::components::icon_button::IconButton;
use crate::components::indicators::PlayState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::tile::Cover;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::anim::request_refresh;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::swatches::{Swatch, Swatches};
use crate::motion;
use crate::notices::Notice;
use crate::theme::{IdText, dp, md, r, raw, to_dp};

/// Total number of story slides.
pub const SLIDE_COUNT: usize = 9;
/// Auto-advance duration per slide.
pub const SLIDE_DURATION: Duration = Duration::from_millis(8000);
/// Refresh step for the progress bars while playing.
const PROGRESS_STEP_MS: u64 = 33;
/// The story's content never gets wider than this, however large the window.
const STAGE_MAX_W: f32 = 1160.0;
/// The title bar above the page (`titlebar::TITLE_H`).
const TITLE_H: f32 = 44.0;
/// The slide's designed size: at this much room every measure below is 1.0 of itself.
const DESIGN_W: f32 = 1240.0;
const DESIGN_H: f32 = 760.0;
/// How far the story shrinks on a small window, and how far it grows on a large one.
const SCALE_MIN: f32 = 0.56;
const SCALE_MAX: f32 = 1.18;
/// The gap between one element's entrance and the next (two `STAGGER_MS` steps of the motion tokens).
const STAGGER_MS: f32 = identity::motion::STAGGER_MS as f32 * 2.0;
/// How long one element takes to arrive (`PANEL`) and how far it rises while it does.
const ITEM_MS: f32 = identity::motion::PANEL.default_ms as f32;
const ITEM_RISE: f32 = identity::motion::ENTER_RISE * 3.0;
/// The cross-fade between two slides (`PAGE`): the old one fades out while the new one fades in.
const FADE_MS: f32 = identity::motion::PAGE.default_ms as f32;
/// A slide scales up from this to 1.0 as it comes in.
const ENTER_SCALE_FROM: f32 = 0.95;
/// A cover scales up from this to 1.0 as it comes in.
const POP_FROM: f32 = 0.9;
/// The number counters run this long (a reveal of a figure, longer than any one move of the motion tokens).
const COUNT_MS: f32 = 1500.0;
/// The top artist's and the top song's cover pulse once, this long, up to `PULSE_PEAK` and back.
const PULSE_MS: f32 = 600.0;
const PULSE_PEAK: f32 = 1.03;
/// The progress segments' height in dp.
const SEGMENT_H: f32 = 5.0;
/// Past this the slide's entrance is over (the last element has arrived and the last counter has counted) and
/// the page stops asking for frames.
const ENTRANCE_END_MS: f32 = {
    let moves = 10.0 * STAGGER_MS + ITEM_MS;
    let counters = 7.0 * STAGGER_MS + COUNT_MS;
    if counters > moves { counters } else { moves }
};

/// The slides, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slide {
    Intro,
    Minutes,
    Moment,
    Artist,
    Artists,
    Song,
    Songs,
    Aura,
    Summary,
}

const SLIDES: [Slide; SLIDE_COUNT] = [
    Slide::Intro,
    Slide::Minutes,
    Slide::Moment,
    Slide::Artist,
    Slide::Artists,
    Slide::Song,
    Slide::Songs,
    Slide::Aura,
    Slide::Summary,
];

/// Next slide index, clamped at the summary. Pure.
pub fn next_slide_index(current: usize) -> usize {
    (current + 1).min(SLIDE_COUNT - 1)
}

/// Previous slide index, clamped at the intro. Pure.
pub fn prev_slide_index(current: usize) -> usize {
    current.saturating_sub(1)
}

/// Fill fraction (0..=1) of progress segment `segment_ix` given current slide and active progress. Pure.
pub fn segment_fill(segment_ix: usize, current: usize, progress: f32) -> f32 {
    if segment_ix < current {
        1.0
    } else if segment_ix == current {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Animated integer count scaled by `progress` (0..=1). Pure.
pub fn scaled_count(target: u64, progress: f32) -> u64 {
    let p = progress.clamp(0.0, 1.0);
    if p >= 1.0 {
        return target;
    }
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let val = (target as f64 * f64::from(p)).round() as u64;
    val.min(target)
}

/// Height fraction of a bar for `plays` against the tallest `max_plays`, grown by the entrance `progress`.
/// An empty bar stays at zero; any other keeps a visible sliver. Pure.
pub fn bar_fraction(plays: u32, max_plays: u32, progress: f32) -> f32 {
    if max_plays == 0 || plays == 0 {
        return 0.0;
    }
    let ratio = (f64::from(plays) / f64::from(max_plays)).clamp(0.0, 1.0) as f32;
    (ratio * progress.clamp(0.0, 1.0)).clamp(0.03, 1.0)
}

/// Formats peak listening hour (`0..=23`) as `"22:00"`, or `"—"` when absent. Pure.
pub fn format_peak_hour(hour: Option<u8>) -> String {
    match hour {
        Some(h) if h < 24 => format!("{h:02}:00"),
        _ => "—".to_owned(),
    }
}

/// `1234567` as `1.234.567` (Italian grouping). Pure.
pub fn thousands(value: u64) -> String {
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

/// What the minutes come to, in the unit that reads best: days from a full day on, else hours and minutes.
/// «1,7 giorni», «12 giorni», «5 h 20 min». Pure.
pub fn span_of_music(minutes: u64) -> String {
    if minutes >= 24 * 60 {
        #[allow(clippy::cast_precision_loss)]
        let days = minutes as f64 / (24.0 * 60.0);
        if days >= 10.0 {
            format!("{} giorni", days.round() as u64)
        } else {
            format!("{days:.1} giorni").replace('.', ",")
        }
    } else {
        format::total(minutes.saturating_mul(60_000))
    }
}

/// A part of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl Period {
    pub const ALL: [Self; 4] = [Self::Morning, Self::Afternoon, Self::Evening, Self::Night];

    pub fn label(self) -> &'static str {
        match self {
            Self::Morning => "Mattina",
            Self::Afternoon => "Pomeriggio",
            Self::Evening => "Sera",
            Self::Night => "Notte",
        }
    }

    /// «Ascolti di più …».
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Morning => "di mattina",
            Self::Afternoon => "nel pomeriggio",
            Self::Evening => "di sera",
            Self::Night => "di notte",
        }
    }

    /// The hours it covers, as the report counts them.
    pub fn hours(self) -> &'static str {
        match self {
            Self::Morning => "06–12",
            Self::Afternoon => "12–18",
            Self::Evening => "18–22",
            Self::Night => "22–06",
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Morning => icons::SUNRISE,
            Self::Afternoon => icons::SUN,
            Self::Evening => icons::SUNSET,
            Self::Night => icons::MOON,
        }
    }

    /// The period of an hour (`0..=23`), with the report's boundaries.
    pub fn of_hour(hour: u8) -> Self {
        match hour {
            6..=11 => Self::Morning,
            12..=17 => Self::Afternoon,
            18..=21 => Self::Evening,
            _ => Self::Night,
        }
    }
}

/// How many plays the profile counts in `period`. Pure.
pub fn period_plays(profile: &TimeOfDayProfile, period: Period) -> u32 {
    match period {
        Period::Morning => profile.morning_plays,
        Period::Afternoon => profile.afternoon_plays,
        Period::Evening => profile.evening_plays,
        Period::Night => profile.night_plays,
    }
}

/// The part of the day with the most plays (the earlier one on a tie); with no counts, the peak hour's. Pure.
pub fn peak_period(profile: &TimeOfDayProfile) -> Option<Period> {
    let best = Period::ALL
        .iter()
        .copied()
        .rev()
        .max_by_key(|&period| period_plays(profile, period))
        .filter(|&period| period_plays(profile, period) > 0);
    best.or_else(|| profile.peak_hour.filter(|&hour| hour < 24).map(Period::of_hour))
}

/// The glyph of an aura.
fn aura_glyph(aura: ListeningAura) -> Glyph {
    match aura {
        ListeningAura::AudiofiloPuro => icons::HEADPHONES,
        ListeningAura::Nottambulo => icons::MOON,
        ListeningAura::Mattiniero => icons::SUNRISE,
        ListeningAura::EsploratoreSonoro => icons::ALBUM,
        ListeningAura::FanDevoto => icons::FAVORITE_BORDER,
        ListeningAura::RitmoQuotidiano => icons::GRAPHIC_EQ,
    }
}

/// The covers the story takes its colours from, best first: the top artist's, the top song's, the second
/// artist's, and so on, without repeats and without blank addresses. Pure.
pub fn cover_sources(report: &WrappedReport) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let artists: Vec<Option<&str>> =
        report.top_artists.iter().take(5).map(|a| a.cover_url.as_deref()).collect();
    let tracks: Vec<Option<&str>> =
        report.top_tracks.iter().take(5).map(|t| t.track.cover_url.as_deref()).collect();
    for ix in 0..artists.len().max(tracks.len()) {
        for url in
            [artists.get(ix).copied().flatten(), tracks.get(ix).copied().flatten()].into_iter().flatten()
        {
            if !url.trim().is_empty() && !out.iter().any(|known| known == url) {
                out.push(url.to_owned());
            }
        }
    }
    out
}

/// Which of `count` covers colours slide `slide`, so that neighbours differ and the top artist and the top song
/// each keep their own slides. `None` without covers. Pure.
fn source_index(slide: Slide, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let wanted = match slide {
        Slide::Intro | Slide::Artist | Slide::Summary => 0,
        Slide::Minutes | Slide::Song => 1,
        Slide::Moment | Slide::Artists => 2,
        Slide::Songs => 3,
        Slide::Aura => 4,
    };
    Some(wanted % count)
}

/// How far element `ix` of a slide has arrived `enter_ms` after the slide came on: `0.0` before its turn, `1.0`
/// once its `ITEM_MS` are over, eased out in between. Pure.
fn arrival_at(enter_ms: f32, ix: usize) -> f32 {
    ease_out(((enter_ms - ix as f32 * STAGGER_MS) / ITEM_MS).clamp(0.0, 1.0))
}

/// How far the counter of element `ix` has counted `enter_ms` after the slide came on: it starts when the
/// element starts to arrive and eases out over `COUNT_MS`. Pure.
fn count_progress(enter_ms: f32, ix: usize) -> f32 {
    ease_out(((enter_ms - ix as f32 * STAGGER_MS) / COUNT_MS).clamp(0.0, 1.0))
}

/// How far the cross-fade between two slides has gone `elapsed_ms` after the change, eased out. Pure.
fn fade_progress(elapsed_ms: f32) -> f32 {
    ease_out((elapsed_ms / FADE_MS).clamp(0.0, 1.0))
}

/// The scale of an incoming slide at cross-fade progress `fade`: `ENTER_SCALE_FROM` up to 1.0. Pure.
fn enter_scale(fade: f32) -> f32 {
    ENTER_SCALE_FROM + (1.0 - ENTER_SCALE_FROM) * fade.clamp(0.0, 1.0)
}

/// The scale of cover element `ix` `enter_ms` after the slide came on: it grows from `POP_FROM` to 1.0 as it
/// arrives and, when `pulse`, swells to `PULSE_PEAK` and back once, `PULSE_MS` long, right after. Pure.
fn cover_scale(enter_ms: f32, ix: usize, pulse: bool) -> f32 {
    let pop = POP_FROM + (1.0 - POP_FROM) * arrival_at(enter_ms, ix);
    if !pulse {
        return pop;
    }
    let t = ((enter_ms - (ix as f32 * STAGGER_MS + ITEM_MS)) / PULSE_MS).clamp(0.0, 1.0);
    let swell = if t < 0.5 { ease_out(t * 2.0) } else { ease_out((1.0 - t) * 2.0) };
    pop + (PULSE_PEAK - 1.0) * swell
}

/// The slide's colours: the text roles are always the identity's; the ground, the lines, the planes and the
/// bright come from the cover's field when the slide has one, else they are the canonical tokens.
#[derive(Clone, Copy)]
struct Ink {
    text: Hsla,
    muted: Hsla,
    accent: Hsla,
    line: Hsla,
    raised: Hsla,
    ground: Hsla,
}

impl Ink {
    fn new(field: Option<Swatch>) -> Self {
        let text = palette::TEXT_PRIMARY;
        match field {
            Some(swatch) => Self {
                text: raw(text),
                // The canonical grey alone is about 3.6:1 on a coloured field, so it is lifted towards
                // `text-primary` (as the DJ page does, D-038).
                muted: raw(md::lerp(palette::TEXT_SECONDARY, text, 0.45)),
                accent: raw(swatch.bright),
                line: raw(md::lerp(swatch.field, text, 0.18)),
                raised: raw(md::lerp(swatch.field, text, 0.13)),
                ground: raw(swatch.field),
            },
            None => Self {
                text: raw(text),
                muted: raw(palette::TEXT_SECONDARY),
                accent: raw(palette::ACCENT_WARM),
                line: raw(palette::BORDER),
                raised: raw(palette::SURFACE_ELEVATED),
                ground: md::window(),
            },
        }
    }
}

pub struct WrappedPage {
    core: Entity<CoreModel>,
    report: Arc<WrappedReport>,
    playback: Arc<PlaybackView>,
    now: Option<(Uuid, PlayState)>,
    slide: usize,
    slide_started: Instant,
    slide_elapsed: Duration,
    last_tick: Option<Instant>,
    manual_paused: bool,
    hover_paused: bool,
    soundtrack_started: bool,
    saving_poster: bool,
    /// The colours of the year's covers (each slide's field).
    swatches: Swatches,
    /// How the slide's designed measures scale to this window (set at every draw).
    scale: f32,
    /// The slide that was on before the last change, while it cross-fades out (`FADE_MS`).
    leaving: Option<usize>,
    /// How long the slide has been on, in ms, for the staggered entrance (set at every draw; large under
    /// reduced motion, so that everything is there at once).
    enter_ms: f32,
    spot: PlayingSpot,
    focus: FocusHandle,
    focus_on_enter: bool,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for WrappedPage {}

impl Focusable for WrappedPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WrappedPage {
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let mut page = Self {
            now: now_playing(&snapshot.playback),
            playback: Arc::clone(&snapshot.playback),
            report: Arc::clone(&snapshot.wrapped),
            slide: 0,
            slide_started: Instant::now(),
            slide_elapsed: Duration::ZERO,
            last_tick: None,
            manual_paused: false,
            hover_paused: false,
            soundtrack_started: false,
            saving_poster: false,
            swatches: Swatches::new(),
            scale: 1.0,
            leaving: None,
            enter_ms: ENTRANCE_END_MS,
            spot: PlayingSpot::new(),
            focus: cx.focus_handle(),
            focus_on_enter: false,
            core,
            _changes: changes,
        };
        page.follow_covers(cx);
        page
    }

    /// Called by `Shell` when opening the Wrapped page.
    pub fn enter(&mut self, _rise: bool, cx: &mut Context<Self>) {
        let snapshot = self.core.read(cx).snapshot();
        self.report = Arc::clone(&snapshot.wrapped);
        self.playback = Arc::clone(&snapshot.playback);
        self.now = now_playing(&self.playback);
        self.core.read(cx).library(LibraryCmd::RefreshWrapped);
        self.reset_story();
        self.follow_covers(cx);
        self.focus_on_enter = true;
        self.soundtrack_started = false;
        self.maybe_start_soundtrack(cx);
        #[cfg(feature = "fixtures")]
        self.open_fixture_slide();
        cx.notify();
    }

    /// Screenshots only: `PSYTIFY_WRAPPED_SLIDE=N` (1-based) opens the story on that slide, held still;
    /// `PSYTIFY_WRAPPED_EMPTY=1` shows the empty report.
    #[cfg(feature = "fixtures")]
    fn open_fixture_slide(&mut self) {
        let wanted =
            std::env::var("PSYTIFY_WRAPPED_SLIDE").ok().and_then(|value| value.trim().parse::<usize>().ok());
        if let Some(number) = wanted {
            self.slide = number.clamp(1, SLIDE_COUNT) - 1;
            self.manual_paused = true;
            self.last_tick = None;
        }
    }

    /// Restarts the story from the first slide.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.reset_story();
        self.maybe_start_soundtrack(cx);
        cx.notify();
    }

    fn reset_story(&mut self) {
        let now = Instant::now();
        self.slide = 0;
        self.leaving = None;
        self.slide_started = now;
        self.slide_elapsed = Duration::ZERO;
        self.last_tick = Some(now);
        self.manual_paused = false;
        // The pointer may have left the chrome by the Close button, whose hover-out never arrives.
        self.hover_paused = false;
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut dirty = false;
        if !Arc::ptr_eq(&snapshot.wrapped, &self.report) {
            self.report = Arc::clone(&snapshot.wrapped);
            self.follow_covers(cx);
            self.maybe_start_soundtrack(cx);
            dirty = true;
        }
        if changed.playback && !Arc::ptr_eq(&snapshot.playback, &self.playback) {
            self.playback = Arc::clone(&snapshot.playback);
            self.now = now_playing(&self.playback);
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    /// Asks for the colours of the covers the slides lie on (each once).
    fn follow_covers(&mut self, cx: &mut Context<Self>) {
        let core = self.core.clone();
        for url in cover_sources(&self.report) {
            self.swatches.follow(&url, &core, |this: &mut Self| &mut this.swatches, cx);
        }
    }

    /// The colours of the cover that slide `slide` lies on, once they have arrived.
    fn field_for(&self, slide: Slide) -> Option<Swatch> {
        let sources = cover_sources(&self.report);
        let url = sources.get(source_index(slide, sources.len())?)?;
        self.swatches.get(url)
    }

    fn maybe_start_soundtrack(&mut self, cx: &mut Context<Self>) {
        if self.soundtrack_started || self.report.is_empty() || self.playback.muted {
            return;
        }
        let tracks = self.report.playlist_tracks();
        let Some(top_track) = tracks.first() else {
            return;
        };
        let already_playing =
            self.playback.is_playing() && self.playback.queue.current().is_some_and(|t| t.id == top_track.id);
        self.soundtrack_started = true;
        if !already_playing {
            self.core.read(cx).playback(PlaybackCmd::Play { tracks: Arc::from(tracks), start: 0 });
        }
    }

    fn is_paused(&self, cx: &App) -> bool {
        self.manual_paused || self.hover_paused || motion::reduced(cx)
    }

    fn go_to_slide(&mut self, target: usize, cx: &mut Context<Self>) {
        let clamped = target.min(SLIDE_COUNT - 1);
        if clamped != self.slide {
            let now = Instant::now();
            self.leaving = Some(self.slide);
            self.slide = clamped;
            self.slide_started = now;
            self.slide_elapsed = Duration::ZERO;
            self.last_tick = Some(now);
            cx.notify();
        }
    }

    fn next_slide(&mut self, cx: &mut Context<Self>) {
        self.go_to_slide(next_slide_index(self.slide), cx);
    }

    fn prev_slide(&mut self, cx: &mut Context<Self>) {
        self.go_to_slide(prev_slide_index(self.slide), cx);
    }

    fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.manual_paused = !self.manual_paused;
        self.last_tick = if self.manual_paused { None } else { Some(Instant::now()) };
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.core.read(cx).playback(PlaybackCmd::ToggleMute);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(PageEvent::Close);
    }

    fn create_wrapped_playlist(&mut self, cx: &mut Context<Self>) {
        let tracks = self.report.playlist_tracks();
        if tracks.is_empty() {
            cx.emit(PageEvent::Notice(Notice::error("Nessun brano disponibile per la playlist.")));
            return;
        }
        let name = format!("Psytify Wrapped {}", self.report.year);
        self.core.read(cx).library(LibraryCmd::CreatePlaylist {
            id: Uuid::new_v4(),
            name: name.clone(),
            tracks,
            pending: Vec::new(),
        });
        cx.emit(PageEvent::Notice(Notice::info(format!("Playlist «{name}» creata in Libreria."))));
        cx.notify();
    }

    fn save_poster_png(&mut self, cx: &mut Context<Self>) {
        if self.saving_poster {
            return;
        }
        self.saving_poster = true;
        cx.notify();

        let report = Arc::clone(&self.report);
        let filename = format!("psytify-wrapped-{}.png", report.year);
        let default_dir = psytify_core::config::downloads_dir();
        // The artwork of the summary: the top artist and the top five songs, asked of the core now.
        let core = self.core.read(cx);
        let artist_art =
            report.top_artists.first().and_then(|a| a.cover_url.clone()).and_then(|u| core.artwork(u));
        let track_art: Vec<_> = report
            .top_tracks
            .iter()
            .take(5)
            .map(|t| t.track.cover_url.clone().and_then(|u| core.artwork(u)))
            .collect();

        cx.spawn(async move |this, cx| {
            let artist = match artist_art {
                Some(answer) => answer.await.ok().flatten(),
                None => None,
            };
            let mut tracks = Vec::with_capacity(track_art.len());
            for answer in track_art {
                tracks.push(match answer {
                    Some(answer) => answer.await.ok().flatten(),
                    None => None,
                });
            }
            let art = PosterArt { artist, tracks };
            let png_result =
                cx.background_spawn(async move { render_wrapped_poster_with(&report, &art) }).await;
            let bytes = match png_result {
                Ok(bytes) => bytes,
                Err(err) => {
                    this.update(cx, |page, cx| {
                        page.saving_poster = false;
                        cx.emit(PageEvent::Notice(Notice::error(format!(
                            "Impossibile creare l'immagine: {err}"
                        ))));
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };

            let prompt_dir = default_dir.clone();
            let prompt_name = filename.clone();
            let receiver =
                cx.update(|cx: &mut App| cx.prompt_for_new_path(&prompt_dir, Some(prompt_name.as_str())));

            let target_path: Option<PathBuf> = match receiver.await {
                Ok(Ok(Some(path))) => Some(path),
                Ok(Ok(None)) => None,
                Ok(Err(_)) | Err(_) => {
                    let fallback = default_dir.join(&filename);
                    let _ = std::fs::create_dir_all(&default_dir);
                    Some(fallback)
                }
            };

            let outcome = match target_path {
                None => Ok(None),
                Some(path) => {
                    let write_path = path.clone();
                    cx.background_spawn(async move { std::fs::write(&write_path, &bytes) })
                        .await
                        .map(|()| Some(path))
                }
            };

            this.update(cx, |page, cx| {
                page.saving_poster = false;
                match outcome {
                    Ok(Some(path)) => cx.emit(PageEvent::Notice(Notice::info(format!(
                        "Immagine salvata in {}",
                        path.display()
                    )))),
                    Ok(None) => {}
                    Err(err) => cx.emit(PageEvent::Notice(Notice::error(format!(
                        "Errore durante il salvataggio: {err}"
                    )))),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A tap on a song of the story: the song plays, or pauses if it is the one playing.
    fn play_track_at(&self, ix: usize, cx: &App) {
        let tracks: Arc<[psytify_core::api::Track]> =
            self.report.top_tracks.iter().take(5).map(|t| t.track.clone()).collect();
        let Some(track) = tracks.get(ix) else {
            return;
        };
        if let Some((id, _)) = self.now
            && id == track.id
        {
            self.core.read(cx).playback(PlaybackCmd::Toggle);
        } else {
            self.core.read(cx).playback(PlaybackCmd::Play { tracks, start: ix });
        }
    }

    fn entrance_progress(&self, now: Instant, cx: &App) -> f32 {
        if motion::reduced(cx) {
            return 1.0;
        }
        let elapsed_ms = now.saturating_duration_since(self.slide_started).as_secs_f32() * 1000.0;
        let t = (elapsed_ms / identity::motion::ARTWORK.default_ms as f32).clamp(0.0, 1.0);
        ease_out(t)
    }

    /// A measure of the design, scaled to the window.
    fn s(&self, value: f32) -> f32 {
        value * self.scale
    }

    // ---------------------------------------------------------------------------------------------------
    // Chrome

    /// The segmented progress bars, the edition label and the buttons.
    fn chrome(&self, progress: f32, paused: bool, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let segments = (0..SLIDE_COUNT).map(|ix| {
            let fill_t = segment_fill(ix, self.slide, progress);
            let active = ix == self.slide && fill_t > 0.0 && fill_t < 1.0;
            // The filled part is `text-primary` a little softened; the active one's leading edge is brighter,
            // with a flat clipped band of the slide's accent just behind it (no outer glow, D-019).
            let mut fill = div()
                .relative()
                .h_full()
                .w(gpui::relative(fill_t))
                .rounded(r(identity::shape::PILL))
                .bg(if active { ink.text.opacity(0.82) } else { ink.text });
            if active {
                fill = fill
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .h_full()
                            .w(dp(SEGMENT_H * 4.0))
                            .rounded(r(identity::shape::PILL))
                            .bg(ink.accent.opacity(0.45)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .h_full()
                            .w(dp(SEGMENT_H * 1.6))
                            .rounded(r(identity::shape::PILL))
                            .bg(ink.text),
                    );
            }
            div()
                .id(("wrapped-seg", ix))
                .flex_1()
                .h(dp(SEGMENT_H))
                .rounded(r(identity::shape::PILL))
                .bg(ink.line)
                .overflow_hidden()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to_slide(ix, cx)))
                .child(fill)
        });

        let pause_icon = if paused { sprite::ICON_PLAY } else { sprite::ICON_PAUSE };
        let pause_tip = if paused { "Riprendi" } else { "Pausa" };
        let mute_icon = if self.playback.muted { sprite::ICON_MUTE } else { sprite::ICON_VOLUME };
        let mute_tip = if self.playback.muted { "Riattiva audio" } else { "Disattiva audio" };

        let controls = div()
            .flex()
            .items_center()
            .gap(dp(S2))
            .child(
                IconButton::new("wrapped-pause", pause_icon)
                    .soft()
                    .tooltip(pause_tip, Some("Spazio"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_pause(cx))),
            )
            .child(
                IconButton::new("wrapped-mute", mute_icon)
                    .soft()
                    .tooltip(mute_tip, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_mute(cx))),
            )
            .child(
                IconButton::new("wrapped-close", sprite::ICON_CLOSE)
                    .soft()
                    .tooltip("Chiudi", Some("Esc"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
            );

        div()
            .id("wrapped-chrome")
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S3))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(|this, hovering: &bool, _, cx| {
                if this.hover_paused != *hovering {
                    this.hover_paused = *hovering;
                    this.last_tick =
                        if *hovering || this.manual_paused { None } else { Some(Instant::now()) };
                    cx.notify();
                }
            }))
            .child(div().w_full().flex().items_center().gap(dp(S1 + 2.0)).children(segments))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id_type(METADATA)
                            .text_color(ink.muted)
                            .child(format!("Psytify Wrapped · {}", self.report.year)),
                    )
                    .child(controls),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------------------------------------------
    // Type

    /// A Geist Sans statement of `size` dp (before the window scale).
    fn statement(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        let size = self.s(size);
        div()
            .id_type(DISPLAY)
            .font_weight(FontWeight::BOLD)
            .text_size(dp(size))
            .line_height(dp(size * 1.04))
            .text_color(color)
            .child(text.into())
    }

    /// Geist Mono at `size` dp: numbers and metadata.
    fn mono(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        let (size, text) = (self.s(size), text.into());
        // Words are Geist Sans, figures Geist Mono (D-050).
        let role = if text.chars().any(char::is_alphabetic) { METADATA } else { NUMERIC };
        div().id_type(role).text_size(dp(size)).line_height(dp(size * 1.15)).text_color(color).child(text)
    }

    /// A large grouped number in Geist Mono: the grouping dots are tightened to a third of a cell, so a
    /// monospaced «2.460» reads as one number and not as two.
    fn big_number(&self, text: &str, size: f32, color: Hsla, dot: Hsla) -> Div {
        let cell = self.s(size) * 0.6;
        let mut row = div().flex().items_baseline();
        for ch in text.chars() {
            row = if ch == '.' {
                row.child(div().ml(dp(-cell * 0.22)).mr(dp(-cell * 0.22)).child(self.mono(".", size, dot)))
            } else {
                row.child(self.mono(ch.to_string(), size, color))
            };
        }
        row
    }

    /// Running text in Geist Sans at `size` dp.
    fn body_text(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        let size = self.s(size);
        div()
            .id_type(BODY)
            .text_size(dp(size))
            .line_height(dp(size * 1.4))
            .text_color(color)
            .child(text.into())
    }

    /// The small mono line above a slide's statement, with its glyph.
    fn kicker(&self, glyph: Glyph, text: impl Into<SharedString>, ink: Ink) -> Div {
        div()
            .flex()
            .items_center()
            .gap(dp(S2))
            .child(Icon::new(glyph, ink.accent).size(self.s(18.0).max(14.0)))
            .child(self.mono(text, 13.0, ink.accent))
    }

    /// A slide's frame: `left` and `right` side by side, wrapping under each other on a narrow window.
    fn split(&self, left: Div, right: Div) -> Div {
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_x(dp(self.s(S8 + S6)))
            .gap_y(dp(self.s(S6)))
            .child(left)
            .child(right)
    }

    /// How far element `ix` of the slide has arrived, `0.0` to `1.0`: each starts `STAGGER_MS` after the one
    /// before and takes `ITEM_MS`, eased out. Everything is there at once under reduced motion.
    fn arrival(&self, ix: usize) -> f32 {
        arrival_at(self.enter_ms, ix)
    }

    /// `content` as element `ix` of the entrance: it fades in and rises into place.
    fn reveal(&self, ix: usize, content: impl IntoElement) -> Div {
        let arrived = self.arrival(ix);
        div().relative().top(dp((1.0 - arrived) * ITEM_RISE)).opacity(arrived).child(content)
    }

    /// `target` as far as the counter of element `ix` has counted: 0 up to `target` over `COUNT_MS`, eased.
    fn counted(&self, target: u64, ix: usize) -> u64 {
        scaled_count(target, count_progress(self.enter_ms, ix))
    }

    /// Cover element `ix` of the entrance: it fades in and grows from 0.9 to 1.0, and with `pulse` swells once
    /// more by 3% right after. The cover keeps its `side` of room in the layout, so nothing around it moves.
    fn reveal_cover(&self, ix: usize, side: f32, pulse: bool, cover: impl FnOnce(f32) -> Cover) -> Div {
        let arrived = self.arrival(ix);
        let drawn = side * cover_scale(self.enter_ms, ix, pulse);
        div()
            .flex_none()
            .w(dp(side))
            .h(dp(side))
            .flex()
            .items_center()
            .justify_center()
            .opacity(arrived)
            .child(div().flex_none().child(cover(drawn)))
    }

    // ---------------------------------------------------------------------------------------------------
    // Slides

    fn render_slide(&self, slide: Slide, enter_t: f32, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        match slide {
            Slide::Intro => self.slide_intro(ink, cx),
            Slide::Minutes => self.slide_minutes(ink),
            Slide::Moment => self.slide_moment(enter_t, ink),
            Slide::Artist => self.slide_artist(ink),
            Slide::Artists => self.slide_artists(ink),
            Slide::Song => self.slide_song(ink),
            Slide::Songs => self.slide_songs(ink, cx),
            Slide::Aura => self.slide_aura(ink),
            Slide::Summary => self.slide_summary(ink, cx),
        }
    }

    /// 1. Intro: the year as a statement, and the year's covers beside it.
    fn slide_intro(&self, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let year = self.report.year;
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .child(self.reveal(0, self.mono("Psytify Wrapped", 14.0, ink.accent)))
            .child(
                self.reveal(
                    1,
                    div()
                        .child(self.statement("Il tuo", 132.0, ink.text))
                        .child(self.statement(year.to_string(), 188.0, ink.accent))
                        .child(self.statement("in musica", 132.0, ink.text)),
                ),
            )
            .child(self.reveal(
                2,
                div().max_w(dp(self.s(520.0))).child(self.body_text(
                    "Un anno di ascolti, raccontato in poche schermate.",
                    22.0,
                    ink.muted,
                )),
            ))
            .child(
                self.reveal(
                    3,
                    div()
                        .pt(dp(self.s(S4)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            Button::new("wrapped-start", "Inizia")
                                .primary()
                                .large()
                                .icon(sprite::ICON_PLAY)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx))),
                        ),
                ),
            );
        // The year's covers, two columns, the second set lower: an editorial stagger, not a grid.
        let sources = cover_sources(&self.report);
        let side = self.s(214.0);
        let column = |first: usize, drop: f32| {
            let mut col = div().flex().flex_col().gap(dp(self.s(S4))).pt(dp(self.s(drop)));
            for (ix, url) in sources.iter().skip(first).step_by(2).take(2).enumerate() {
                col = col.child(self.reveal_cover(2 + first + ix * 2, side, false, |drawn| {
                    Cover::new(drawn).radius(identity::shape::TILE).url(Some(SharedString::from(url.clone())))
                }));
            }
            col
        };
        if sources.is_empty() {
            return left.into_any_element();
        }
        let covers = div().flex().gap(dp(self.s(S4))).child(column(0, 0.0)).child(column(1, 64.0));
        self.split(left, covers).into_any_element()
    }

    /// 2. Minutes listened: the number at a scale that fills the canvas, the three counts as a column.
    fn slide_minutes(&self, ink: Ink) -> AnyElement {
        let report = &self.report;
        let minutes = thousands(self.counted(report.total_minutes, 2));
        let stat = |ix: usize, label: &str, value: u64| {
            self.reveal(
                4 + ix,
                div()
                    .w(dp(self.s(300.0)))
                    .pt(dp(self.s(S3)))
                    .border_t_1()
                    .border_color(ink.line)
                    .flex()
                    .flex_col()
                    .gap(dp(S1))
                    .child(self.mono(thousands(self.counted(value, 4 + ix)), 76.0, ink.text))
                    .child(self.mono(label, 13.0, ink.muted)),
            )
        };
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .child(self.reveal(0, self.kicker(icons::CLOCK, "Il tuo tempo", ink)))
            .child(self.reveal(1, self.body_text("Quest'anno hai ascoltato", 30.0, ink.muted)))
            .child(
                self.reveal(
                    2,
                    div()
                        .flex()
                        .items_end()
                        .gap(dp(self.s(S4)))
                        .child(self.big_number(&minutes, 212.0, ink.accent, ink.accent))
                        .child(div().pb(dp(self.s(S7))).child(self.statement("minuti", 52.0, ink.text))),
                ),
            )
            .child(
                self.reveal(
                    3,
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S3))
                        .child(Icon::new(icons::HEADPHONES, ink.text).size(self.s(32.0).max(20.0)))
                        .child(self.statement(
                            format!("= {} di musica", span_of_music(report.total_minutes)),
                            38.0,
                            ink.text,
                        )),
                ),
            );
        let right = div()
            .flex()
            .flex_col()
            .gap(dp(self.s(S6)))
            .child(stat(0, "Ascolti", report.total_plays))
            .child(stat(1, "Brani diversi", report.unique_tracks as u64))
            .child(stat(2, "Artisti", report.unique_artists as u64));
        self.split(left, right).into_any_element()
    }

    /// 3. The part of the day that is yours, with the four parts as a bar chart.
    fn slide_moment(&self, enter_t: f32, ink: Ink) -> AnyElement {
        let profile = &self.report.time_profile;
        let peak = peak_period(profile);
        let max = Period::ALL.iter().map(|&p| period_plays(profile, p)).max().unwrap_or(0);
        let total: u32 = Period::ALL.iter().map(|&p| period_plays(profile, p)).sum();
        let chart_h = self.s(340.0);
        let col_w = self.s(96.0);

        let columns = Period::ALL.iter().enumerate().map(|(ix, &period)| {
            let plays = period_plays(profile, period);
            let is_peak = peak == Some(period);
            let fraction = bar_fraction(plays, max, enter_t);
            let tone = if is_peak { ink.accent } else { ink.muted };
            let share = if total == 0 { 0 } else { (u64::from(plays) * 100 / u64::from(total)) as u32 };
            self.reveal(
                3 + ix,
                div()
                    .w(dp(col_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(S2))
                    .child(self.mono(
                        format!("{share}%"),
                        if is_peak { 22.0 } else { 16.0 },
                        if is_peak { ink.accent } else { ink.muted },
                    ))
                    .child(
                        div().h(dp(chart_h)).w_full().flex().items_end().child(
                            div()
                                .w_full()
                                .h(dp(chart_h * fraction))
                                .rounded_t(r(identity::shape::S))
                                .bg(if is_peak { ink.accent } else { ink.raised }),
                        ),
                    )
                    .child(
                        div().pt(dp(S1)).child(Icon::new(period.glyph(), tone).size(self.s(28.0).max(18.0))),
                    )
                    .child(self.body_text(period.label(), 16.0, if is_peak { ink.text } else { ink.muted }))
                    .child(self.mono(period.hours(), 12.0, ink.muted)),
            )
        });

        let (phrase, glyph) = match peak {
            Some(period) => (period.phrase(), period.glyph()),
            None => ("in ogni momento", icons::CLOCK),
        };
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .max_w(dp(self.s(520.0)))
            .child(self.reveal(0, self.kicker(glyph, "Il tuo momento", ink)))
            .child(self.reveal(1, self.body_text("Ascolti di più", 30.0, ink.muted)))
            .child(self.reveal(2, self.statement(phrase, 92.0, ink.accent)))
            .child(
                self.reveal(
                    3,
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S2))
                        .child(Icon::new(icons::CLOCK, ink.text).size(self.s(20.0).max(14.0)))
                        .child(self.mono(
                            format!("Il picco alle {}", format_peak_hour(profile.peak_hour)),
                            18.0,
                            ink.text,
                        )),
                ),
            );
        let right = div().flex().items_end().gap(dp(self.s(S5))).children(columns);
        self.split(left, right).into_any_element()
    }

    /// 4. The top artist: the portrait as large as the canvas allows, the name as a statement.
    fn slide_artist(&self, ink: Ink) -> AnyElement {
        let Some(artist) = self.report.top_artists.first() else {
            return self.empty_slide(ink);
        };
        let side = self.s(470.0);
        let plays = thousands(self.counted(u64::from(artist.plays), 4));
        let left = self.reveal_cover(0, side, true, |drawn| {
            Cover::new(drawn).circle().url(artist.cover_url.clone().map(SharedString::from))
        });
        let mut right = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .max_w(dp(self.s(640.0)))
            .child(self.reveal(1, self.kicker(icons::TROPHY, "Artista n. 1", ink)))
            .child(self.reveal(2, self.body_text("Il tuo artista n.1", 30.0, ink.muted)))
            .child(self.reveal(3, self.statement(artist.name.clone(), 108.0, ink.text)))
            .child(self.reveal(
                4,
                div().flex().items_baseline().gap(dp(S3)).child(self.mono(plays, 76.0, ink.accent)).child(
                    self.body_text(
                        format!("ascolti · {}% del tuo anno", artist.share_percent),
                        22.0,
                        ink.muted,
                    ),
                ),
            ));
        if let Some(track) = &artist.top_track {
            right = right.child(
                self.reveal(
                    5,
                    div()
                        .pt(dp(self.s(S3)))
                        .flex()
                        .flex_col()
                        .gap(dp(S1))
                        .child(self.mono("Il brano che hai amato di più", 12.0, ink.muted))
                        .child(self.statement(track.clone(), 30.0, ink.text)),
                ),
            );
        }
        self.split(left, right).into_any_element()
    }

    /// 5. The five artists: big ranked rows, each with its portrait and a bar of its share of the top one's plays.
    fn slide_artists(&self, ink: Ink) -> AnyElement {
        let artists = &self.report.top_artists;
        if artists.is_empty() {
            return self.empty_slide(ink);
        }
        let most = artists.iter().map(|a| a.plays).max().unwrap_or(1).max(1);
        let rows = artists.iter().take(5).enumerate().map(|(ix, artist)| {
            let arrived = self.arrival(1 + ix);
            let top = ix == 0;
            let share = (artist.plays as f32 / most as f32).clamp(0.0, 1.0) * arrived;
            let tone = if top { ink.accent } else { ink.muted };
            div()
                .w_full()
                .relative()
                .top(dp((1.0 - arrived) * ITEM_RISE))
                .opacity(arrived)
                .h(dp(self.s(112.0)))
                .flex()
                .items_center()
                .gap(dp(self.s(S5)))
                .border_b_1()
                .border_color(ink.line)
                .child(div().w(dp(self.s(76.0))).child(self.mono(format!("{:02}", ix + 1), 48.0, tone)))
                .child(
                    Cover::new(self.s(80.0)).circle().url(artist.cover_url.clone().map(SharedString::from)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(self.s(S2)))
                        .child(div().truncate().child(self.statement(
                            artist.name.clone(),
                            if top { 48.0 } else { 36.0 },
                            ink.text,
                        )))
                        .child(
                            div()
                                .h(dp(self.s(6.0)))
                                .w_full()
                                .rounded(r(identity::shape::PILL))
                                .bg(ink.line)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(share))
                                        .rounded(r(identity::shape::PILL))
                                        .bg(tone),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(dp(self.s(96.0)))
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(self.mono(thousands(u64::from(artist.plays)), 30.0, ink.text))
                        .child(self.mono("ascolti", 11.0, ink.muted)),
                )
        });
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .max_w(dp(self.s(400.0)))
            .child(self.reveal(0, self.kicker(icons::LYRICS, "I tuoi artisti", ink)))
            .child(self.reveal(0, self.statement("I tuoi artisti più ascoltati", 76.0, ink.text)));
        let right = div()
            .w(dp(self.s(700.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(ink.line)
            .children(rows);
        self.split(left, right).into_any_element()
    }

    /// 6. The top song: the cover large, the title as a statement.
    fn slide_song(&self, ink: Ink) -> AnyElement {
        let Some(top) = self.report.top_tracks.first() else {
            return self.empty_slide(ink);
        };
        let side = self.s(470.0);
        let plays = thousands(self.counted(u64::from(top.plays), 5));
        let left = self.reveal_cover(0, side, true, |drawn| {
            Cover::new(drawn)
                .radius(identity::shape::TILE)
                .url(top.track.cover_url.clone().map(SharedString::from))
        });
        let playing = self.now.is_some_and(|(id, state)| id == top.track.id && state == PlayState::Playing);
        let mut right = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .max_w(dp(self.s(640.0)))
            .child(self.reveal(1, self.kicker(icons::MUSIC_NOTE, "Brano n. 1", ink)))
            .child(self.reveal(2, self.body_text("La tua canzone n.1", 30.0, ink.muted)))
            .child(self.reveal(3, self.statement(top.track.title.clone(), 92.0, ink.text)))
            .child(self.reveal(4, self.body_text(top.track.artist.name.clone(), 34.0, ink.muted)))
            .child(self.reveal(
                5,
                div().flex().items_baseline().gap(dp(S3)).child(self.mono(plays, 76.0, ink.accent)).child(
                    self.body_text(
                        format!("ascolti · {}", format::total(u64::from(top.minutes) * 60_000)),
                        22.0,
                        ink.muted,
                    ),
                ),
            ));
        if playing {
            right = right.child(
                self.reveal(
                    6,
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S2))
                        .child(Icon::new(icons::GRAPHIC_EQ, ink.accent).size(self.s(20.0).max(14.0)))
                        .child(self.mono("In riproduzione", 13.0, ink.accent)),
                ),
            );
        }
        self.split(left, right).into_any_element()
    }

    /// 7. The five songs: big ranked rows with the cover, the title, the artist and the bar of the plays.
    fn slide_songs(&self, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let tracks = &self.report.top_tracks;
        if tracks.is_empty() {
            return self.empty_slide(ink);
        }
        let most = tracks.iter().map(|t| t.plays).max().unwrap_or(1).max(1);
        let rows = tracks.iter().take(5).enumerate().map(|(ix, item)| {
            let current = self.now.is_some_and(|(id, _)| id == item.track.id);
            let arrived = self.arrival(1 + ix);
            let top = ix == 0;
            let share = (item.plays as f32 / most as f32).clamp(0.0, 1.0) * arrived;
            let tone = if top || current { ink.accent } else { ink.muted };
            div()
                .id(("wrapped-song", ix))
                .w_full()
                .relative()
                .top(dp((1.0 - arrived) * ITEM_RISE))
                .opacity(arrived)
                .h(dp(self.s(112.0)))
                .flex()
                .items_center()
                .gap(dp(self.s(S5)))
                .border_b_1()
                .border_color(ink.line)
                .cursor_pointer()
                .hover(|style| style.bg(md::alpha(palette::TEXT_PRIMARY, 0.05)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_track_at(ix, cx)))
                .child(div().w(dp(self.s(76.0))).child(self.mono(format!("{:02}", ix + 1), 48.0, tone)))
                .child(
                    Cover::new(self.s(80.0))
                        .radius(identity::shape::S)
                        .url(item.track.cover_url.clone().map(SharedString::from)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(S1))
                        .child(div().truncate().child(self.statement(
                            item.track.title.clone(),
                            if top { 34.0 } else { 30.0 },
                            ink.text,
                        )))
                        .child(div().truncate().child(self.body_text(
                            item.track.artist.name.clone(),
                            17.0,
                            ink.muted,
                        )))
                        .child(
                            div()
                                .pt(dp(S1))
                                .h(dp(self.s(6.0)))
                                .w_full()
                                .rounded(r(identity::shape::PILL))
                                .bg(ink.line)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(share))
                                        .rounded(r(identity::shape::PILL))
                                        .bg(tone),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(dp(self.s(96.0)))
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(self.mono(thousands(u64::from(item.plays)), 30.0, ink.text))
                        .child(self.mono("ascolti", 11.0, ink.muted)),
                )
        });
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .max_w(dp(self.s(400.0)))
            .child(self.reveal(0, self.kicker(icons::QUEUE_MUSIC, "I tuoi brani", ink)))
            .child(self.reveal(0, self.statement("I tuoi brani più ascoltati", 76.0, ink.text)));
        let right = div()
            .w(dp(self.s(720.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(ink.line)
            .children(rows);
        self.split(left, right).into_any_element()
    }

    /// 8. The listening aura, with what the year added up to.
    fn slide_aura(&self, ink: Ink) -> AnyElement {
        let report = &self.report;
        let cell = |ix: usize, glyph: Glyph, value: String, label: &str| {
            self.reveal(
                3 + ix,
                div()
                    .w(dp(self.s(240.0)))
                    .pt(dp(self.s(S4)))
                    .border_t_1()
                    .border_color(ink.line)
                    .flex()
                    .flex_col()
                    .gap(dp(S2))
                    .child(Icon::new(glyph, ink.accent).size(self.s(26.0).max(16.0)))
                    .child(self.mono(value, 76.0, ink.text))
                    .child(self.mono(label, 13.0, ink.muted)),
            )
        };
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .max_w(dp(self.s(520.0)))
            .child(self.reveal(0, self.kicker(aura_glyph(report.aura), "La tua aura", ink)))
            .child(self.reveal(1, self.body_text("La tua aura d'ascolto", 30.0, ink.muted)))
            .child(self.reveal(2, self.statement(report.aura.label(), 100.0, ink.accent)))
            .child(self.reveal(3, self.body_text(report.aura.description(), 24.0, ink.muted)));
        let right = div()
            .flex()
            .flex_wrap()
            .gap_x(dp(self.s(S6)))
            .gap_y(dp(self.s(S6)))
            .w(dp(self.s(520.0)))
            .max_w_full()
            .child(cell(
                0,
                icons::SPEAKER,
                format!("{}%", self.counted(u64::from(report.lossless_percent), 3)),
                "Lossless",
            ))
            .child(cell(
                1,
                icons::GROUPS,
                thousands(self.counted(report.unique_artists as u64, 4)),
                "Artisti",
            ))
            .child(cell(
                2,
                icons::MUSIC_NOTE,
                thousands(self.counted(report.unique_tracks as u64, 5)),
                "Brani diversi",
            ))
            .child(cell(3, icons::HEADPHONES, thousands(self.counted(report.total_plays, 6)), "Ascolti"));
        self.split(left, right).into_any_element()
    }

    /// 9. The summary: a shareable card in the top artist's colour, and what to do with it.
    fn slide_summary(&self, _page_ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let report = &self.report;
        // The page is neutral; the card is the one coloured thing, and its text reads on its own field.
        let ink = Ink::new(self.field_for(Slide::Summary));
        let card_w = self.s(640.0);
        let artists = report.top_artists.iter().take(5).enumerate().map(|(ix, artist)| {
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(dp(S3))
                .h(dp(self.s(42.0)))
                .child(div().w(dp(self.s(22.0))).child(self.mono(
                    format!("{}", ix + 1),
                    14.0,
                    if ix == 0 { ink.accent } else { ink.muted },
                )))
                .child(
                    Cover::new(self.s(32.0)).circle().url(artist.cover_url.clone().map(SharedString::from)),
                )
                .child(div().flex_1().min_w_0().truncate().child(self.body_text(
                    artist.name.clone(),
                    16.0,
                    ink.text,
                )))
        });
        let tracks = report.top_tracks.iter().take(5).enumerate().map(|(ix, item)| {
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(dp(S3))
                .h(dp(self.s(42.0)))
                .child(
                    Cover::new(self.s(32.0))
                        .radius(identity::shape::XS)
                        .url(item.track.cover_url.clone().map(SharedString::from)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(self.body_text(
                            item.track.title.clone(),
                            15.0,
                            ink.text,
                        )))
                        .child(div().truncate().child(self.body_text(
                            item.track.artist.name.clone(),
                            12.0,
                            ink.muted,
                        ))),
                )
                .child(self.mono(format!("{}", ix + 1), 13.0, if ix == 0 { ink.accent } else { ink.muted }))
        });
        let top = report.top_artists.first();
        let hero = div()
            .w_full()
            .flex()
            .items_center()
            .gap(dp(self.s(S5)))
            .child(
                Cover::new(self.s(156.0))
                    .radius(identity::shape::TILE)
                    .url(top.and_then(|a| a.cover_url.clone()).map(SharedString::from)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(dp(S1))
                    .child(self.mono("Artista n. 1", 12.0, ink.muted))
                    .child(div().truncate().child(self.statement(
                        top.map_or("—".to_owned(), |a| a.name.clone()),
                        44.0,
                        ink.text,
                    )))
                    .child(self.mono(
                        top.map_or(String::new(), |a| {
                            format!("{} ascolti · {}%", thousands(u64::from(a.plays)), a.share_percent)
                        }),
                        14.0,
                        ink.accent,
                    )),
            );
        let column_head = |text: &str| self.mono(text.to_owned(), 12.0, ink.accent);
        let card = div()
            .w(dp(card_w))
            .max_w_full()
            .flex_none()
            .p(dp(self.s(S6)))
            .flex()
            .flex_col()
            .gap(dp(self.s(S5)))
            .rounded(r(identity::shape::HERO))
            .bg(ink.ground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mono(format!("Psytify Wrapped · {}", report.year), 13.0, ink.accent))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(dp(S2))
                            .child(Icon::new(aura_glyph(report.aura), ink.text).size(self.s(18.0).max(13.0)))
                            .child(self.mono(report.aura.label(), 12.0, ink.text)),
                    ),
            )
            .child(hero)
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(dp(S3))
                    .child(self.big_number(&thousands(report.total_minutes), 80.0, ink.accent, ink.accent))
                    .child(div().pb(dp(self.s(S3))).child(self.body_text(
                        format!("minuti · {}", span_of_music(report.total_minutes)),
                        17.0,
                        ink.muted,
                    ))),
            )
            .child(
                div()
                    .pt(dp(self.s(S4)))
                    .border_t_1()
                    .border_color(ink.line)
                    .flex()
                    .gap(dp(self.s(S5)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().pb(dp(S2)).child(column_head("Top artisti")))
                            .children(artists),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().pb(dp(S2)).child(column_head("Top brani")))
                            .children(tracks),
                    ),
            );

        let button_w = self.s(300.0).max(240.0);
        let page = Ink::new(None);
        let actions = div()
            .w(dp(button_w))
            .max_w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(S3))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.reveal(1, self.statement("Il tuo riepilogo", 52.0, page.text)))
            .child(self.reveal(
                2,
                self.body_text(
                    "Condividilo come immagine, salvalo come playlist o riascolta tutto da capo.",
                    17.0,
                    page.muted,
                ),
            ))
            .child(
                self.reveal(
                    3,
                    div()
                        .pt(dp(S2))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(dp(S3))
                        .child(
                            Button::new("wrapped-share", "Condividi il tuo Wrapped")
                                .primary()
                                .large()
                                .icon(icons::ICON_SHARE)
                                .width(button_w)
                                .loading(self.saving_poster)
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.save_poster_png(cx)),
                                ),
                        )
                        .child(
                            Button::new("wrapped-playlist", "Salva come playlist")
                                .secondary()
                                .large()
                                .icon(icons::ICON_PLAYLIST_ADD)
                                .width(button_w)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.create_wrapped_playlist(cx)
                                })),
                        )
                        .child(
                            Button::new("wrapped-replay", "Riascolta")
                                .ghost()
                                .large()
                                .icon(icons::ICON_RESTART)
                                .width(button_w)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reset(cx))),
                        ),
                ),
            );
        self.split(self.reveal(0, card), actions).into_any_element()
    }

    /// The colours of `slide`: its cover's field, or the neutral tokens (the empty story, the summary's page).
    fn slide_ink(&self, slide: Slide, empty: bool) -> Ink {
        Ink::new(if empty || slide == Slide::Summary { None } else { self.field_for(slide) })
    }

    /// The report has nothing to tell yet: one calm slide.
    fn empty_slide(&self, ink: Ink) -> AnyElement {
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .child(Icon::new(icons::HEADPHONES, ink.muted).size(self.s(40.0).max(24.0)))
            .child(div().max_w(dp(self.s(820.0))).child(self.statement("Ascolta un po' di musica e torna qui", 88.0, ink.text)))
            .child(div().max_w(dp(self.s(560.0))).child(self.body_text(
                "Il tuo Wrapped si costruisce con gli ascolti dell'anno: niente numeri finché non ce ne sono.",
                20.0,
                ink.muted,
            )))
            .into_any_element()
    }
}

impl Render for WrappedPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.spot.clear();
        if self.focus_on_enter {
            self.focus_on_enter = false;
            window.focus(&self.focus, cx);
        }
        let now = Instant::now();
        let paused = self.is_paused(cx);
        let empty = self.report.is_empty() || fixture_empty();

        // The slide's designed size scaled to the window under the title bar.
        let (view_w, view_h) = (to_dp(window.viewport_size().width), to_dp(window.viewport_size().height));
        let margin = psytify_design::tokens::size::frame_margin(view_w);
        let room_w = (view_w - 2.0 * margin).min(STAGE_MAX_W);
        let room_h = view_h - TITLE_H - 96.0;
        self.scale = (room_w / DESIGN_W).min(room_h / DESIGN_H).clamp(SCALE_MIN, SCALE_MAX);

        if !empty && !paused && self.slide + 1 < SLIDE_COUNT {
            if let Some(last) = self.last_tick {
                // A frame after a gap (the story was not drawn, e.g. under the stage) counts as one step, not
                // the whole gap, so no slide is skipped.
                let step =
                    now.saturating_duration_since(last).min(Duration::from_millis(PROGRESS_STEP_MS * 4));
                self.slide_elapsed = self.slide_elapsed.saturating_add(step);
            }
            self.last_tick = Some(now);
            if self.slide_elapsed >= SLIDE_DURATION {
                self.leaving = Some(self.slide);
                self.slide = next_slide_index(self.slide);
                self.slide_elapsed = Duration::ZERO;
                self.slide_started = now;
            }
            request_refresh(window, cx, PROGRESS_STEP_MS);
        } else {
            self.last_tick = None;
        }

        let enter_t = self.entrance_progress(now, cx);
        self.enter_ms = if motion::reduced(cx) {
            ENTRANCE_END_MS
        } else {
            now.saturating_duration_since(self.slide_started).as_secs_f32() * 1000.0
        };
        if self.enter_ms < ENTRANCE_END_MS {
            window.request_animation_frame();
        }
        // The cross-fade: the slide that was on stays drawn (fully arrived) under the new one while it fades out.
        let fade = if motion::reduced(cx) { 1.0 } else { fade_progress(self.enter_ms) };
        if fade >= 1.0 {
            self.leaving = None;
        }
        let progress = if self.slide + 1 >= SLIDE_COUNT {
            1.0
        } else {
            (self.slide_elapsed.as_secs_f32() / SLIDE_DURATION.as_secs_f32()).clamp(0.0, 1.0)
        };

        let slide = if empty { Slide::Intro } else { SLIDES[self.slide.min(SLIDE_COUNT - 1)] };
        let navigable = !empty && slide != Slide::Summary;
        // The slide's colours: the field of its cover, or the neutral tokens (the empty story, the summary's page).
        let ink = self.slide_ink(slide, empty);
        let leaving = self.leaving.filter(|_| !empty).map(|ix| SLIDES[ix.min(SLIDE_COUNT - 1)]);
        let leaving_ink = leaving.map(|gone| self.slide_ink(gone, false));

        let mut root = div()
            .id("wrapped-page")
            .key_context("WrappedPage")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(md::window())
            // The colour fields cross-fade with the slides: the old one stays as the ground and the new one
            // comes in over it, so there is never a bare page between two slides.
            .children(leaving_ink.map(|gone| div().absolute().top_0().left_0().size_full().bg(gone.ground)))
            .child(
                div().absolute().top_0().left_0().size_full().bg(ink.ground).opacity(if leaving.is_some() {
                    fade
                } else {
                    self.arrival(0)
                }),
            )
            .on_action(cx.listener(|this, _: &TogglePlay, _, cx| {
                this.toggle_pause(cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(
                |this, event: &KeyDownEvent, _, cx| match event.keystroke.key.as_str() {
                    "left" => {
                        this.prev_slide(cx);
                        cx.stop_propagation();
                    }
                    "right" => {
                        this.next_slide(cx);
                        cx.stop_propagation();
                    }
                    "space" => {
                        this.toggle_pause(cx);
                        cx.stop_propagation();
                    }
                    "escape" => {
                        this.close(cx);
                        cx.stop_propagation();
                    }
                    _ => {}
                },
            ));

        // The two halves of the canvas go back and forth; the chrome and the slide's own buttons sit over them.
        if navigable {
            root = root
                .child(
                    div()
                        .id("wrapped-zone-prev")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(gpui::relative(0.5))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.prev_slide(cx))),
                )
                .child(
                    div()
                        .id("wrapped-zone-next")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(gpui::relative(0.5))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx))),
                );
        }

        // The slide that is leaving, drawn as it stood once fully arrived; the new one grows in from 95%.
        let base_scale = self.scale;
        let base_enter = self.enter_ms;
        let outgoing = leaving.map(|gone| {
            self.enter_ms = ENTRANCE_END_MS;
            let element = self.render_slide(gone, 1.0, leaving_ink.unwrap_or(ink), cx);
            self.enter_ms = base_enter;
            element
        });
        if leaving.is_some() {
            self.scale = base_scale * enter_scale(fade);
        }
        let incoming = if empty { self.empty_slide(ink) } else { self.render_slide(slide, enter_t, ink, cx) };
        self.scale = base_scale;
        let body = div()
            .id("wrapped-body")
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(dp(STAGE_MAX_W))
            .flex()
            .flex_col()
            .justify_center()
            .relative()
            .children(outgoing.map(|gone| {
                // Out of the layout, over the same area, and not to be touched while it goes.
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .opacity(1.0 - fade)
                    .occlude()
                    .child(gone)
            }))
            .child(div().w_full().opacity(if leaving.is_some() { fade } else { 1.0 }).child(incoming));

        let chrome = if empty {
            // Nothing to count: only the edition and the way out.
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id_type(METADATA)
                        .text_color(ink.muted)
                        .child(format!("Psytify Wrapped · {}", self.report.year)),
                )
                .child(
                    div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
                        IconButton::new("wrapped-close", sprite::ICON_CLOSE)
                            .soft()
                            .tooltip("Chiudi", Some("Esc"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
                    ),
                )
                .into_any_element()
        } else {
            self.chrome(progress, paused, ink, cx)
        };

        root.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .px(dp(margin))
                .pt(dp(S4))
                .pb(dp(S5))
                .flex()
                .flex_col()
                .items_center()
                .gap(dp(S4))
                .child(div().w_full().max_w(dp(STAGE_MAX_W)).child(chrome))
                .child(body),
        )
    }
}

/// Screenshots only: `PSYTIFY_WRAPPED_EMPTY=1` shows the empty report whatever the data.
#[cfg(feature = "fixtures")]
fn fixture_empty() -> bool {
    std::env::var_os("PSYTIFY_WRAPPED_EMPTY").is_some()
}

#[cfg(not(feature = "fixtures"))]
fn fixture_empty() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report_with(artists: &[Option<&str>], tracks: &[Option<&str>]) -> WrappedReport {
        use psytify_core::api::models::fixtures;
        use psytify_core::wrapped::{WrappedArtist, WrappedTrack};
        WrappedReport {
            top_artists: artists
                .iter()
                .enumerate()
                .map(|(ix, cover)| WrappedArtist {
                    id: Uuid::from_u128(ix as u128 + 1),
                    name: format!("Artista {ix}"),
                    plays: 1,
                    share_percent: 1,
                    cover_url: cover.map(str::to_owned),
                    top_track: None,
                })
                .collect(),
            top_tracks: tracks
                .iter()
                .enumerate()
                .map(|(ix, cover)| {
                    let mut track = fixtures::track(ix as u128 + 1);
                    track.cover_url = cover.map(str::to_owned);
                    WrappedTrack { track, plays: 1, minutes: 1 }
                })
                .collect(),
            ..WrappedReport::default()
        }
    }

    #[test]
    fn the_covers_alternate_artist_and_song_without_repeats_or_blanks() {
        let report =
            report_with(&[Some("a1"), Some("a2"), None], &[Some("t1"), Some("a2"), Some(" "), Some("t4")]);
        assert_eq!(cover_sources(&report), ["a1", "t1", "a2", "t4"]);
        assert!(cover_sources(&WrappedReport::default()).is_empty());
    }

    #[test]
    fn every_slide_lies_on_one_of_the_covers_and_none_without_covers() {
        for slide in SLIDES {
            assert_eq!(source_index(slide, 0), None);
            assert_eq!(source_index(slide, 1), Some(0), "one cover colours them all");
            assert!(source_index(slide, 3).is_some_and(|ix| ix < 3));
        }
        // The top artist and the top song keep their own colours when there are covers enough, and the
        // neighbours differ.
        assert_eq!(source_index(Slide::Artist, 6), Some(0));
        assert_eq!(source_index(Slide::Song, 6), Some(1));
        assert_ne!(source_index(Slide::Intro, 6), source_index(Slide::Minutes, 6));
        assert_ne!(source_index(Slide::Minutes, 6), source_index(Slide::Moment, 6));
    }

    #[test]
    fn the_entrance_staggers_in_order_and_ends() {
        // At the start nothing has arrived; the first element goes first, the next ones a step later each.
        assert_eq!(arrival_at(0.0, 0), 0.0);
        assert!(arrival_at(ITEM_MS / 2.0, 0) > 0.0);
        assert_eq!(arrival_at(ITEM_MS / 2.0, 6), 0.0);
        let mid = STAGGER_MS + ITEM_MS / 2.0;
        assert!(arrival_at(mid, 0) > arrival_at(mid, 1) && arrival_at(mid, 1) > arrival_at(mid, 2));
        // Eased: ahead of linear at half time. Everything has landed by the end, and under reduced motion
        // (`ENTRANCE_END_MS` from the start) all at once.
        assert!(arrival_at(ITEM_MS / 2.0, 0) > 0.5);
        for ix in 0..10 {
            assert_eq!(arrival_at(ENTRANCE_END_MS, ix), 1.0);
        }
    }

    #[test]
    fn counters_count_up_over_a_second_and_a_half_and_end_before_the_entrance_does() {
        assert_eq!(count_progress(0.0, 2), 0.0);
        let mid = 2.0 * STAGGER_MS + COUNT_MS / 2.0;
        assert!(count_progress(mid, 2) > 0.5 && count_progress(mid, 2) < 1.0);
        assert_eq!(count_progress(2.0 * STAGGER_MS + COUNT_MS, 2), 1.0);
        for ix in 0..8 {
            assert_eq!(count_progress(ENTRANCE_END_MS, ix), 1.0);
        }
        assert_eq!(scaled_count(1000, count_progress(ENTRANCE_END_MS, 7)), 1000);
    }

    #[test]
    fn slides_cross_fade_and_scale_up_into_place() {
        assert_eq!(fade_progress(0.0), 0.0);
        assert_eq!(fade_progress(FADE_MS), 1.0);
        assert!(fade_progress(FADE_MS / 2.0) > 0.5);
        assert!((enter_scale(0.0) - 0.95).abs() < 1e-6);
        assert_eq!(enter_scale(1.0), 1.0);
    }

    #[test]
    fn covers_grow_in_and_the_top_ones_pulse_once() {
        assert!((cover_scale(0.0, 0, false) - POP_FROM).abs() < 1e-6);
        assert_eq!(cover_scale(ENTRANCE_END_MS, 0, false), 1.0);
        // The pulse starts when the cover has arrived, peaks and settles back to 1.0.
        let landed = ITEM_MS;
        assert!((cover_scale(landed, 0, true) - 1.0).abs() < 1e-6);
        let peak = cover_scale(landed + PULSE_MS / 2.0, 0, true);
        assert!((peak - PULSE_PEAK).abs() < 1e-4);
        assert!((cover_scale(landed + PULSE_MS, 0, true) - 1.0).abs() < 1e-6);
        assert!(cover_scale(ENTRANCE_END_MS, 0, true) <= 1.0 + 1e-6);
    }

    #[test]
    fn slide_navigation_clamps_to_story_bounds() {
        assert_eq!(prev_slide_index(0), 0);
        assert_eq!(prev_slide_index(3), 2);
        assert_eq!(next_slide_index(0), 1);
        assert_eq!(next_slide_index(SLIDE_COUNT - 1), SLIDE_COUNT - 1);
        assert_eq!(SLIDES.len(), SLIDE_COUNT);
    }

    #[test]
    fn segment_fills_completed_active_and_future_bars() {
        assert_eq!(segment_fill(0, 2, 0.5), 1.0);
        assert_eq!(segment_fill(1, 2, 0.5), 1.0);
        assert!((segment_fill(2, 2, 0.35) - 0.35).abs() < 1e-6);
        assert_eq!(segment_fill(3, 2, 0.35), 0.0);
        assert_eq!(segment_fill(2, 2, 1.5), 1.0);
    }

    #[test]
    fn scaled_counts_and_bars_stay_in_valid_ranges() {
        assert_eq!(scaled_count(240, 0.0), 0);
        assert_eq!(scaled_count(240, 0.5), 120);
        assert_eq!(scaled_count(240, 1.0), 240);
        assert_eq!(bar_fraction(0, 10, 1.0), 0.0);
        assert!((bar_fraction(5, 10, 1.0) - 0.5).abs() < 1e-6);
        assert_eq!(bar_fraction(10, 10, 1.0), 1.0);
        assert!(bar_fraction(1, 1000, 1.0) >= 0.03);
    }

    #[test]
    fn peak_hour_formats_cleanly() {
        assert_eq!(format_peak_hour(Some(22)), "22:00");
        assert_eq!(format_peak_hour(Some(4)), "04:00");
        assert_eq!(format_peak_hour(Some(25)), "—");
        assert_eq!(format_peak_hour(None), "—");
    }

    #[test]
    fn numbers_group_in_threes_with_dots() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1.000");
        assert_eq!(thousands(2_460), "2.460");
        assert_eq!(thousands(1_234_567), "1.234.567");
    }

    #[test]
    fn minutes_read_as_days_from_a_full_day() {
        assert_eq!(span_of_music(2_460), "1,7 giorni");
        assert_eq!(span_of_music(1_440), "1,0 giorni");
        assert_eq!(span_of_music(20_000), "14 giorni");
        assert_eq!(span_of_music(320), format::total(320 * 60_000));
    }

    #[test]
    fn the_peak_period_is_the_busiest_one_or_the_peak_hours() {
        let profile =
            TimeOfDayProfile { evening_plays: 9, night_plays: 4, morning_plays: 4, ..Default::default() };
        assert_eq!(peak_period(&profile), Some(Period::Evening));
        // A tie goes to the earlier part of the day.
        let tie = TimeOfDayProfile { morning_plays: 5, night_plays: 5, ..Default::default() };
        assert_eq!(peak_period(&tie), Some(Period::Morning));
        // No counts: the hour decides; no hour: nothing is claimed.
        let hour = TimeOfDayProfile { peak_hour: Some(23), ..Default::default() };
        assert_eq!(peak_period(&hour), Some(Period::Night));
        assert_eq!(peak_period(&TimeOfDayProfile::default()), None);
        assert_eq!(Period::of_hour(5), Period::Night);
        assert_eq!(Period::of_hour(6), Period::Morning);
        assert_eq!(Period::of_hour(12), Period::Afternoon);
        assert_eq!(Period::of_hour(18), Period::Evening);
        assert_eq!(Period::of_hour(22), Period::Night);
    }
}
