//! «Psytify Wrapped» (`Page::Wrapped`, D-039, redone in D-042 and in D-057): the year in listening as a story of nine
//! slides, each as large as the window.
//!
//! Every slide is in a world of its own, the one its cover chooses and never its neighbour's, and the next floods the
//! window from where the listener pressed. The story is told in full light by night too: `Shell` turns it on while the
//! page is open ([`world_now`], `world::show_full`) and hides the sidebar, the deck and the player bar
//! (`PageEvent::Close` brings them back). One thing is the protagonist of each slide and is as large as its room: a
//! figure, a name, a record. Lists and counts lie on a slab.
//!
//! Chrome: segments that fill over `SLIDE_DURATION` (paused by Space, by the pointer over them and by reduced motion),
//! the left and right halves of the window go back and forth, `←` `→` `Space` `Esc` on the keyboard, and the keys for
//! pause, sound and close.
//!
//! Slides: intro, minutes, time of day, first artist, five artists, first song, five songs, aura, summary. On entering a
//! slide its elements rise and fade in one after the other, `STAGGER` apart (an eased 280 ms move each); under reduced
//! motion everything is there at once. An empty report is one calm slide.

use crate::components::press::Press as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Window, div, relative,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::PlaybackState;
use psytify_core::snapshot::{ListeningAura, PlaybackView, TimeOfDayProfile, WrappedReport};
use psytify_core::wrapped::{PosterArt, render_wrapped_poster_with};
use psytify_design::identity;
use psytify_design::identity::lacquer::{POSTER, ROW, SLEEVE, THROW_SLAB};
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S8};
use psytify_design::identity::typography::BODY;
use psytify_design::identity::world::WORLDS;
use psytify_design::sprite;
use psytify_design::tokens::motion::ease_out;
use uuid::Uuid;

use super::PageEvent;
use super::mixes_page::round_the_wheel;
use super::track_list::now_playing;
use crate::actions::TogglePlay;
use crate::components::button::Button;
use crate::components::icon_button::IconButton;
use crate::components::indicators::PlayState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::record::{Record, SleeveAndRecord};
use crate::components::tile::Cover;
use crate::core_model::{Changed, CoreModel};
use crate::covers::Covers;
use crate::format;
use crate::md::anim::request_refresh;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::lacquer::{Lacquer as _, sun};
use crate::motion;
use crate::notices::Notice;
use crate::theme::{
    DisplayText as _, IdText as _, TitleRoom, dp, fit_title, geist_weight, md, title_block, to_dp,
};
use crate::titlebar::TITLE_H;
use crate::world::Look;

/// Total number of story slides.
pub const SLIDE_COUNT: usize = 9;
/// Auto-advance duration per slide.
pub const SLIDE_DURATION: Duration = Duration::from_millis(8000);
/// Refresh step for the progress bars while playing.
const PROGRESS_STEP_MS: u64 = 33;
/// The story's content never gets wider than this, however large the window.
const STAGE_MAX_W: f32 = 1160.0;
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
/// The number counters run this long (a reveal of a figure, longer than any one move of the motion tokens).
const COUNT_MS: f32 = 1500.0;
/// The progress segments' height in dp.
const SEGMENT_H: f32 = 6.0;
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

/// The diameters of the four suns of the day: their areas are as the plays. The largest is `most`, or less until all of
/// them, at least `foot` wide each and `gap` apart, stand in `room`. A part of the day with no plays has none. Pure.
fn suns(plays: [u32; 4], room: f32, gap: f32, foot: f32, most: f32) -> [f32; 4] {
    let max = plays.iter().copied().max().unwrap_or(0);
    if max == 0 {
        return [0.0; 4];
    }
    let at = |most: f32| plays.map(|plays| most * (f64::from(plays) / f64::from(max)).sqrt() as f32);
    let taken = |across: [f32; 4]| across.iter().map(|size| size.max(foot)).sum::<f32>() + 3.0 * gap;
    let mut size = most;
    // The feet alone may be wider than the room: then the suns stop at theirs.
    while taken(at(size)) > room && size > foot {
        size *= 0.97;
    }
    at(size)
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

/// The world of every slide: the one its cover asks for, or the nearest round the wheel that its neighbours do not
/// have. The slides of the first artist and of the first song choose before the others. Pure.
fn slide_worlds(asked: [Option<usize>; SLIDE_COUNT]) -> [usize; SLIDE_COUNT] {
    let mut given: [Option<usize>; SLIDE_COUNT] = [None; SLIDE_COUNT];
    let first = |ix: &usize| matches!(SLIDES[*ix], Slide::Artist | Slide::Song);
    let order = (0..SLIDE_COUNT).filter(first).chain((0..SLIDE_COUNT).filter(|ix| !first(ix)));
    for ix in order {
        let near = [ix.checked_sub(1).and_then(|before| given[before]), given.get(ix + 1).copied().flatten()];
        let wanted = asked[ix].unwrap_or(ix % WORLDS.len());
        given[ix] =
            Some(round_the_wheel(wanted).find(|world| !near.contains(&Some(*world))).unwrap_or(wanted));
    }
    given.map(Option::unwrap_or_default)
}

/// The world slide `slide` of `report` is in. The empty story is at home.
pub fn world_of(report: &WrappedReport, slide: usize, cx: &mut App) -> usize {
    if report.is_empty() || fixture_empty() {
        return crate::world::house_ix();
    }
    let sources = cover_sources(report);
    let asked = SLIDES.map(|slide| {
        let url = sources.get(source_index(slide, sources.len())?)?;
        Covers::world(url, cx)
    });
    slide_worlds(asked)[slide.min(SLIDE_COUNT - 1)]
}

/// What a slide is drawn with: its world as it is by day.
#[derive(Clone, Copy)]
struct Ink {
    look: &'static Look,
    text: Hsla,
    muted: Hsla,
    accent: Hsla,
    line: Hsla,
}

impl Ink {
    fn of(world: usize) -> Self {
        let look = crate::world::lit_of(world);
        let planes = &look.planes;
        Self {
            look,
            text: md::c(planes.text),
            muted: md::c(planes.soft),
            accent: md::c(planes.mark),
            line: md::alpha(planes.text, 0.18),
        }
    }
}

/// The side of the keys of the chrome.
const CHROME_KEY: f32 = 42.0;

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
    /// The story is the page on screen: only then may it start its song. The page hears the core
    /// from startup, hidden too.
    on_screen: bool,
    saving_poster: bool,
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
        Self {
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
            on_screen: false,
            saving_poster: false,
            scale: 1.0,
            leaving: None,
            enter_ms: ENTRANCE_END_MS,
            spot: PlayingSpot::new(),
            focus: cx.focus_handle(),
            focus_on_enter: false,
            core,
            _changes: changes,
        }
    }

    /// Called by `Shell` when opening the Wrapped page.
    pub fn enter(&mut self, _rise: bool, cx: &mut Context<Self>) {
        let snapshot = self.core.read(cx).snapshot();
        self.report = Arc::clone(&snapshot.wrapped);
        self.playback = Arc::clone(&snapshot.playback);
        self.now = now_playing(&self.playback);
        self.core.read(cx).library(LibraryCmd::RefreshWrapped);
        self.reset_story();
        self.focus_on_enter = true;
        self.on_screen = true;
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

    /// Called by `Shell` when another page takes its place.
    pub fn leave(&mut self) {
        self.on_screen = false;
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
        if changed.playback && !Arc::ptr_eq(&snapshot.playback, &self.playback) {
            self.playback = Arc::clone(&snapshot.playback);
            self.now = now_playing(&self.playback);
            dirty = true;
        }
        if !Arc::ptr_eq(&snapshot.wrapped, &self.report) {
            self.report = Arc::clone(&snapshot.wrapped);
            self.maybe_start_soundtrack(cx);
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    /// What the story tells and the slide it is at, for the world the window is in.
    pub fn on_page(&self) -> (Arc<WrappedReport>, usize) {
        (Arc::clone(&self.report), self.slide)
    }

    fn maybe_start_soundtrack(&mut self, cx: &mut Context<Self>) {
        if !self.on_screen || self.soundtrack_started || self.report.is_empty() || self.playback.muted {
            return;
        }
        let tracks = self.report.playlist_tracks();
        if tracks.is_empty() {
            return;
        }
        // Decided once: what the listener hears now, or chooses later, stays.
        self.soundtrack_started = true;
        if !something_playing(&self.playback.state) {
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

    /// The segments, the edition and the keys.
    fn chrome(&self, progress: f32, paused: bool, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let segments = (0..SLIDE_COUNT).map(|ix| {
            div()
                .id(("wrapped-seg", ix))
                .flex_1()
                .h(dp(SEGMENT_H))
                .rounded_full()
                .bg(ink.line)
                .overflow_hidden()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_press(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to_slide(ix, cx)))
                .child(
                    div()
                        .h_full()
                        .w(relative(segment_fill(ix, self.slide, progress)))
                        .rounded_full()
                        .bg(ink.text),
                )
        });

        let pause_icon = if paused { sprite::ICON_PLAY } else { sprite::ICON_PAUSE };
        let pause_tip = if paused { "Riprendi" } else { "Pausa" };
        let mute_icon = if self.playback.muted { sprite::ICON_MUTE } else { sprite::ICON_VOLUME };
        let mute_tip = if self.playback.muted { "Riattiva audio" } else { "Disattiva audio" };

        let controls = div()
            .flex()
            .items_center()
            .gap(dp(S3))
            .child(
                IconButton::new("wrapped-pause", pause_icon)
                    .table()
                    .size(CHROME_KEY)
                    .tooltip(pause_tip, Some("Spazio"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_pause(cx))),
            )
            .child(
                IconButton::new("wrapped-mute", mute_icon)
                    .table()
                    .size(CHROME_KEY)
                    .tooltip(mute_tip, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_mute(cx))),
            )
            .child(self.close_key(cx));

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
                    .child(self.edition(ink))
                    .child(controls),
            )
            .into_any_element()
    }

    /// The way out.
    fn close_key(&self, cx: &Context<Self>) -> IconButton {
        IconButton::new("wrapped-close", sprite::ICON_CLOSE)
            .table()
            .size(CHROME_KEY)
            .tooltip("Chiudi", Some("Esc"))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx)))
    }

    /// «Psytify Wrapped · 2026».
    fn edition(&self, ink: Ink) -> Div {
        div()
            .id_type(BODY)
            .font_weight(geist_weight(600))
            .text_color(ink.text)
            .child(format!("Psytify Wrapped · {}", self.report.year))
    }

    // ---------------------------------------------------------------------------------------------------
    // Type

    /// Words or a figure in the display face at `size` dp (before the window's scale).
    fn statement(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        div().display(POSTER.at(self.s(size))).text_color(color).child(text.into())
    }

    /// A name as large as its `room` (width and height) lets it be on at most `lines` lines, `most` dp at the most.
    fn name(&self, text: &str, most: f32, room: (f32, f32), lines: usize, color: Hsla, cx: &App) -> Div {
        let width = self.s(room.0);
        let room = TitleRoom { width, height: self.s(room.1), lines, least: self.s(34.0) };
        let (lines, size) = fit_title(text, POSTER.at(self.s(most)), room, cx);
        title_block(lines, size, width, color, cx)
    }

    /// Running text at `size` dp.
    fn body_text(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        let size = self.s(size).max(12.0);
        div()
            .id_type(BODY)
            .text_size(dp(size))
            .line_height(dp(size * 1.4))
            .text_color(color)
            .child(text.into())
    }

    /// What a slide is about, in one line over its protagonist.
    fn lead(&self, text: impl Into<SharedString>, ink: Ink) -> Div {
        self.body_text(text, 28.0, ink.text).font_weight(geist_weight(500))
    }

    /// A count with what it counts, for a slab.
    fn count(&self, value: String, size: f32, label: &str, ink: Ink) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(dp(self.s(S1)))
            .child(self.statement(value, size, ink.text).whitespace_nowrap())
            .child(self.body_text(label.to_owned(), 17.0, ink.muted))
    }

    /// A slide's frame: `left` and `right` side by side, under each other on a narrow window.
    fn split(&self, left: Div, right: Div) -> Div {
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(dp(self.s(S8)))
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

    // ---------------------------------------------------------------------------------------------------
    // Slides

    fn render_slide(&self, slide: Slide, enter_t: f32, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        match slide {
            Slide::Intro => self.slide_intro(ink, cx),
            Slide::Minutes => self.slide_minutes(ink, cx),
            Slide::Moment => self.slide_moment(enter_t, ink, cx),
            Slide::Artist => self.slide_artist(ink, cx),
            Slide::Artists => self.slide_artists(ink),
            Slide::Song => self.slide_song(ink, cx),
            Slide::Songs => self.slide_songs(ink, cx),
            Slide::Aura => self.slide_aura(ink, cx),
            Slide::Summary => self.slide_summary(ink, cx),
        }
    }

    /// 1. The year, as large as a poster, and its records thrown on the table.
    fn slide_intro(&self, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .child(self.reveal(0, self.statement("Il tuo", 116.0, ink.text)))
            .child(self.reveal(1, self.statement(self.report.year.to_string(), 268.0, ink.accent)))
            .child(self.reveal(2, self.statement("in musica", 116.0, ink.text)))
            .child(
                self.reveal(
                    3,
                    div()
                        .pt(dp(self.s(S8)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            Button::new("wrapped-start", "Inizia")
                                .primary()
                                .hero()
                                .icon(sprite::ICON_PLAY)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx))),
                        ),
                ),
            );
        let sources = cover_sources(&self.report);
        if sources.is_empty() {
            return left.into_any_element();
        }
        // Two columns, the second one lower: thrown there, not filed.
        let side = self.s(218.0);
        let column = |first: usize, drop: f32| {
            let mut col = div().flex().flex_col().gap(dp(self.s(S6))).pt(dp(self.s(drop)));
            for (ix, url) in sources.iter().skip(first).step_by(2).take(2).enumerate() {
                let ix = 2 + first + ix * 2;
                let out = 0.30 * self.arrival(ix + 1);
                let art = SleeveAndRecord::new(side, Some(url.clone().into())).out(out).look(ink.look);
                col = col.child(self.reveal(ix, div().w(dp(SleeveAndRecord::width(side, 0.30))).child(art)));
            }
            col
        };
        let records = div().flex().gap(dp(self.s(S5))).child(column(0, 0.0)).child(column(1, 84.0));
        self.split(left, records).into_any_element()
    }

    /// 2. The minutes, as wide as the window, and what they are made of.
    fn slide_minutes(&self, ink: Ink, cx: &App) -> AnyElement {
        let report = &self.report;
        // The size is the final figure's, so the digits do not change it while they count up.
        let room =
            TitleRoom { width: self.s(DESIGN_W), height: self.s(300.0), lines: 1, least: self.s(90.0) };
        let (_, size) = fit_title(&thousands(report.total_minutes), POSTER.at(self.s(340.0)), room, cx);
        let minutes = thousands(self.counted(report.total_minutes, 1));
        let stat = |ix: usize, label: &str, value: u64| {
            div().flex_1().min_w_0().child(self.count(
                thousands(self.counted(value, 3 + ix)),
                64.0,
                label,
                ink,
            ))
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .child(self.reveal(0, self.lead("Quest'anno hai ascoltato", ink)))
            .child(
                self.reveal(1, div().display(size).text_color(ink.accent).whitespace_nowrap().child(minutes)),
            )
            .child(
                self.reveal(
                    2,
                    div()
                        .pt(dp(self.s(S5)))
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .gap_x(dp(self.s(S5)))
                        .child(self.statement("minuti", 92.0, ink.text))
                        .child(self.lead(format!("{} di musica", span_of_music(report.total_minutes)), ink)),
                ),
            )
            .child(
                self.reveal(
                    3,
                    div()
                        .w_full()
                        .lacquer()
                        .px(dp(self.s(S8)))
                        .py(dp(self.s(S6)))
                        .flex()
                        .gap(dp(self.s(S6)))
                        .child(stat(0, "Ascolti", report.total_plays))
                        .child(stat(1, "Brani diversi", report.unique_tracks as u64))
                        .child(stat(2, "Artisti", report.unique_artists as u64)),
                )
                .w_full()
                .pt(dp(self.s(S8 + S4))),
            )
            .into_any_element()
    }

    /// 3. The part of the day that is yours: four suns on one horizon, each as large as what was played under it.
    fn slide_moment(&self, enter_t: f32, ink: Ink, cx: &App) -> AnyElement {
        let profile = &self.report.time_profile;
        let peak = peak_period(profile);
        let plays = Period::ALL.map(|period| period_plays(profile, period));
        let total: u32 = plays.iter().sum();
        let (gap, foot) = (self.s(S6), self.s(150.0));
        let across = suns(plays, self.s(STAGE_MAX_W), gap, foot, self.s(330.0));
        let tallest = across.iter().copied().fold(self.s(120.0), f32::max);

        let columns = Period::ALL.into_iter().zip(across).zip(plays).enumerate().map(
            |(ix, ((period, size), plays))| {
                let is_peak = peak == Some(period);
                let share = if total == 0 { 0 } else { u64::from(plays) * 100 / u64::from(total) };
                let grown = size * enter_t.clamp(0.0, 1.0);
                let (face, on_face) = if is_peak {
                    (ink.accent, md::c(ink.look.planes.on_mark))
                } else {
                    (md::c(ink.look.planes.slab), ink.text)
                };
                let mut disc = div()
                    .size(dp(grown))
                    .rounded_full()
                    .bg(face)
                    .shadow(sun(THROW_SLAB * 1.4, md::c(ink.look.planes.shadow)))
                    .flex()
                    .items_center()
                    .justify_center();
                if grown > self.s(56.0) {
                    disc =
                        disc.child(Icon::new(period.glyph(), on_face).size((grown * 0.34).clamp(16.0, 84.0)));
                }
                div()
                    .w(dp(size.max(foot)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().h(dp(tallest)).flex().items_end().child(disc))
                    .child(
                        self.reveal(
                            2 + ix,
                            div()
                                .pt(dp(self.s(S5)))
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(self.statement(period.label(), 30.0, ink.text))
                                .child(
                                    self.body_text(format!("{share}% · {}", period.hours()), 17.0, ink.text)
                                        .whitespace_nowrap(),
                                ),
                        ),
                    )
            },
        );
        let phrase = peak.map_or("in ogni momento", Period::phrase);
        let peak_hour = profile
            .peak_hour
            .map(|_| self.lead(format!("Il picco è alle {}", format_peak_hour(profile.peak_hour)), ink));
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .child(
                self.reveal(
                    0,
                    div()
                        .w_full()
                        .flex()
                        .justify_between()
                        .child(self.lead("Ascolti di più", ink))
                        .children(peak_hour),
                )
                .w_full(),
            )
            .child(self.reveal(1, self.name(phrase, 210.0, (STAGE_MAX_W, 200.0), 1, ink.text, cx)))
            .child(
                div()
                    .relative()
                    .w_full()
                    .pt(dp(self.s(S5)))
                    .flex()
                    .justify_between()
                    .children(columns)
                    // The horizon.
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(dp(self.s(S5) + tallest))
                            .w_full()
                            .h(dp(3.0))
                            .rounded_full()
                            .bg(ink.text),
                    ),
            )
            .into_any_element()
    }

    /// 4. The first artist: the record with the portrait on its label, and the name.
    fn slide_artist(&self, ink: Ink, cx: &App) -> AnyElement {
        let Some(artist) = self.report.top_artists.first() else {
            return self.empty_slide(ink);
        };
        let side = self.s(560.0);
        let plays = thousands(self.counted(u64::from(artist.plays), 3));
        let record = Record::new(side)
            .label(artist.cover_url.clone().map(SharedString::from))
            .portrait()
            .rim(md::c(ink.look.planes.slab));
        let left = self.reveal(
            0,
            div().rounded_full().shadow(sun(THROW_SLAB * 1.8, md::c(ink.look.planes.shadow))).child(record),
        );
        let mut right = div()
            .w(dp(self.s(540.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .child(self.reveal(1, self.lead("Il tuo artista numero uno", ink)))
            .child(self.reveal(2, self.name(&artist.name, 176.0, (540.0, 300.0), 3, ink.text, cx)))
            .child(self.reveal(
                3,
                self.plays_line(plays, format!("ascolti, il {}% del tuo anno", artist.share_percent), ink),
            ));
        if let Some(track) = &artist.top_track {
            right = right.child(self.reveal(
                4,
                self.body_text(format!("Il brano che hai amato di più: {track}"), 20.0, ink.text),
            ));
        }
        self.split(left, right).into_any_element()
    }

    /// How many times, in the action colour, and what they were.
    fn plays_line(&self, plays: String, what: String, ink: Ink) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x(dp(self.s(S4)))
            .child(self.statement(plays, 84.0, ink.accent))
            .child(self.body_text(what, 21.0, ink.text))
    }

    /// One of five on the slab: its place, its picture, its name, how many plays, and how they compare with the
    /// first's.
    fn ranked(
        &self,
        ix: usize,
        art: AnyElement,
        name: &str,
        by: Option<&str>,
        plays: (u32, u32),
        ink: Ink,
    ) -> Div {
        let (own, most) = plays;
        let share = (own as f32 / most.max(1) as f32).clamp(0.0, 1.0) * self.arrival(1 + ix);
        let mut words = div().flex_1().min_w_0().flex().flex_col().child(
            div()
                .display(POSTER.at(self.s(if by.is_some() { 27.0 } else { 32.0 })))
                .line_height(dp(self.s(36.0)))
                .truncate()
                .text_color(ink.text)
                .child(name.to_owned()),
        );
        if let Some(by) = by {
            words = words.child(self.body_text(by.to_owned(), 16.0, ink.muted).truncate());
        }
        let bar = div()
            .mt(dp(self.s(S2)))
            .h(dp(self.s(8.0)))
            .w_full()
            .rounded_full()
            .bg(md::c(ink.look.scheme.surface_container_high))
            .child(div().h_full().w(relative(share)).rounded_full().bg(if ix == 0 {
                ink.accent
            } else {
                ink.muted
            }));
        div()
            .h(dp(self.s(108.0)))
            .mx(dp(self.s(S3)))
            .px(dp(self.s(S4)))
            .rounded(dp(ROW))
            .flex()
            .items_center()
            .gap(dp(self.s(S5)))
            .child(
                self.statement((ix + 1).to_string(), 46.0, if ix == 0 { ink.accent } else { ink.text })
                    .w(dp(self.s(40.0)))
                    .flex_none(),
            )
            .child(art)
            .child(words.child(bar))
            .child(
                div()
                    .w(dp(self.s(92.0)))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        self.statement(thousands(u64::from(own)), 32.0, ink.text)
                            .line_height(dp(self.s(36.0))),
                    )
                    .child(self.body_text("ascolti", 14.0, ink.muted)),
            )
    }

    /// The five of a slide: the words on the left, the slab with the rows on the right.
    fn five(&self, words: [&'static str; 3], rows: Vec<AnyElement>, ink: Ink) -> AnyElement {
        let [over, name, under] = words;
        let left = div()
            .flex()
            .flex_col()
            .items_start()
            .child(self.reveal(0, self.statement(over, 76.0, ink.text)))
            .child(self.reveal(0, self.statement(name, 124.0, ink.accent)))
            .child(self.reveal(0, self.statement(under, 76.0, ink.text)));
        let slab = div()
            .w(dp(self.s(690.0)))
            .max_w_full()
            .lacquer()
            .py(dp(self.s(S3)))
            .flex()
            .flex_col()
            .children(rows);
        self.split(left, self.reveal(1, slab)).into_any_element()
    }

    /// 5. The five artists.
    fn slide_artists(&self, ink: Ink) -> AnyElement {
        let artists = &self.report.top_artists;
        if artists.is_empty() {
            return self.empty_slide(ink);
        }
        let most = artists.iter().map(|a| a.plays).max().unwrap_or(1);
        let rows = artists.iter().take(5).enumerate().map(|(ix, artist)| {
            let art = Cover::new(self.s(76.0))
                .named(artist.name.clone())
                .url(artist.cover_url.clone().map(SharedString::from))
                .circle();
            self.ranked(ix, art.into_any_element(), &artist.name, None, (artist.plays, most), ink)
                .opacity(self.arrival(1 + ix))
                .into_any_element()
        });
        self.five(["I tuoi", "artisti", "dell'anno"], rows.collect(), ink)
    }

    /// 6. The first song: its sleeve with the record out, and the title.
    fn slide_song(&self, ink: Ink, cx: &App) -> AnyElement {
        let Some(top) = self.report.top_tracks.first() else {
            return self.empty_slide(ink);
        };
        let side = self.s(430.0);
        let plays = thousands(self.counted(u64::from(top.plays), 4));
        let art = SleeveAndRecord::new(side, top.track.cover_url.clone().map(SharedString::from))
            .named(top.track.title.clone())
            .out(0.46 * self.arrival(3))
            .look(ink.look);
        let left = self.reveal(0, div().w(dp(SleeveAndRecord::width(side, 0.46))).child(art));
        let playing = self.now.is_some_and(|(id, state)| id == top.track.id && state == PlayState::Playing);
        let mut right = div()
            .w(dp(self.s(500.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S4)))
            .child(self.reveal(1, self.lead("La tua canzone numero uno", ink)))
            .child(self.reveal(2, self.name(&top.track.title, 150.0, (500.0, 300.0), 3, ink.text, cx)))
            .child(self.reveal(3, self.body_text(top.track.artist.name.clone(), 30.0, ink.text)))
            .child(self.reveal(
                4,
                self.plays_line(
                    plays,
                    format!("ascolti, {}", format::total(u64::from(top.minutes) * 60_000)),
                    ink,
                ),
            ));
        if playing {
            right = right.child(
                self.reveal(
                    5,
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S2))
                        .child(Icon::new(icons::GRAPHIC_EQ, ink.text).size(self.s(22.0).max(14.0)))
                        .child(self.body_text("La stai ascoltando", 18.0, ink.text)),
                ),
            );
        }
        self.split(left, right).into_any_element()
    }

    /// 7. The five songs: a press on a row plays it.
    fn slide_songs(&self, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let tracks = &self.report.top_tracks;
        if tracks.is_empty() {
            return self.empty_slide(ink);
        }
        let most = tracks.iter().map(|t| t.plays).max().unwrap_or(1);
        let chosen = md::c(ink.look.planes.chosen);
        let rows: Vec<AnyElement> = tracks
            .iter()
            .take(5)
            .enumerate()
            .map(|(ix, item)| {
                let current = self.now.is_some_and(|(id, _)| id == item.track.id);
                let art = Cover::new(self.s(76.0))
                    .named(item.track.title.clone())
                    .url(item.track.cover_url.clone().map(SharedString::from))
                    .radius(SLEEVE);
                let by = item.track.artist.name.as_str();
                let mut row = self.ranked(
                    ix,
                    art.into_any_element(),
                    &item.track.title,
                    Some(by),
                    (item.plays, most),
                    ink,
                );
                if current {
                    row = row.bg(chosen);
                }
                row.id(("wrapped-song", ix))
                    .opacity(self.arrival(1 + ix))
                    .cursor_pointer()
                    .hover(|style| style.bg(chosen))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_press(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_track_at(ix, cx)))
                    .into_any_element()
            })
            .collect();
        self.five(["I tuoi", "brani", "dell'anno"], rows, ink)
    }

    /// 8. The listening aura, read by Kaki, with what the year added up to.
    fn slide_aura(&self, ink: Ink, cx: &App) -> AnyElement {
        let report = &self.report;
        let side = self.s(440.0);
        let left = self.reveal(
            0,
            div()
                .relative()
                .size(dp(side))
                .rounded_full()
                .bg(md::c(ink.look.planes.pool))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui::img(crate::md::brand::dj_character(true))
                        .size(dp(side * 0.84))
                        .object_fit(gpui::ObjectFit::Contain),
                ),
        );
        let cell = |ix: usize, value: String, label: &str| {
            div().flex_1().min_w_0().child(self.count(value, 46.0, label, ink)).opacity(self.arrival(3 + ix))
        };
        let counts = div()
            .w_full()
            .lacquer()
            .px(dp(self.s(S6)))
            .py(dp(self.s(S5)))
            .flex()
            .gap(dp(self.s(S5)))
            .child(cell(0, thousands(self.counted(report.total_plays, 3)), "Ascolti"))
            .child(cell(1, thousands(self.counted(report.unique_tracks as u64, 3)), "Brani diversi"))
            .child(cell(2, thousands(self.counted(report.unique_artists as u64, 3)), "Artisti"))
            .child(cell(3, format!("{}%", self.counted(u64::from(report.lossless_percent), 3)), "Lossless"));
        let right = div()
            .w(dp(self.s(640.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S5)))
            .child(self.reveal(0, self.lead("La tua aura d'ascolto", ink)))
            .child(self.reveal(1, self.name(report.aura.label(), 170.0, (640.0, 290.0), 2, ink.text, cx)))
            .child(self.reveal(2, self.body_text(report.aura.description(), 22.0, ink.text)))
            .child(self.reveal(3, counts).w_full());
        self.split(left, right).into_any_element()
    }

    /// 9. The year on one slab, and what to do with it.
    fn slide_summary(&self, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let report = &self.report;
        let line = |ix: usize, art: AnyElement, name: String, by: Option<String>| {
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(dp(self.s(S3)))
                // Two lines of text never touch, however small the window.
                .h(dp(self.s(50.0).max(if by.is_some() { 38.0 } else { 30.0 })))
                .child(
                    self.statement((ix + 1).to_string(), 20.0, if ix == 0 { ink.accent } else { ink.muted })
                        .flex_none()
                        .w(dp(self.s(18.0))),
                )
                .child(art)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(self.body_text(name, 16.0, ink.text).font_weight(geist_weight(600)).truncate())
                        .children(by.map(|by| self.body_text(by, 13.0, ink.muted).truncate())),
                )
        };
        let small = self.s(38.0).max(26.0);
        let artists = report.top_artists.iter().take(5).enumerate().map(|(ix, artist)| {
            let art = Cover::new(small)
                .named(artist.name.clone())
                .url(artist.cover_url.clone().map(SharedString::from))
                .circle();
            line(ix, art.into_any_element(), artist.name.clone(), None)
        });
        let tracks = report.top_tracks.iter().take(5).enumerate().map(|(ix, item)| {
            let art = Cover::new(small)
                .named(item.track.title.clone())
                .url(item.track.cover_url.clone().map(SharedString::from))
                .radius(SLEEVE);
            line(ix, art.into_any_element(), item.track.title.clone(), Some(item.track.artist.name.clone()))
        });
        let list = |title: &'static str, rows: Vec<Div>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(self.statement(title, 24.0, ink.text).pb(dp(self.s(S3))))
                .children(rows)
        };
        let card = div()
            .w(dp(self.s(700.0)))
            .max_w_full()
            .flex_none()
            .lacquer()
            .p(dp(self.s(S6 + S2)))
            .flex()
            .flex_col()
            .gap(dp(self.s(S5)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.body_text("Psytify Wrapped", 17.0, ink.text).font_weight(geist_weight(600)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(dp(S2))
                            .child(Icon::new(aura_glyph(report.aura), ink.text).size(self.s(20.0).max(13.0)))
                            .child(self.body_text(report.aura.label(), 17.0, ink.text)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(self.statement(report.year.to_string(), 148.0, ink.accent))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(self.statement(thousands(report.total_minutes), 62.0, ink.text))
                            .child(self.body_text("minuti", 17.0, ink.muted)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(dp(self.s(S6)))
                    .child(list("Artisti", artists.collect()))
                    .child(list("Brani", tracks.collect())),
            );

        let button_w = self.s(330.0).max(240.0);
        let actions = div()
            .w(dp(button_w))
            .max_w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S5)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.reveal(1, self.statement("Ecco il tuo anno", 78.0, ink.text)))
            .child(
                self.reveal(
                    2,
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(dp(S4))
                        .child(
                            Button::new("wrapped-share", "Salva come immagine")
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
                                .table()
                                .large()
                                .icon(icons::ICON_PLAYLIST_ADD)
                                .width(button_w)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.create_wrapped_playlist(cx)
                                })),
                        )
                        .child(
                            Button::new("wrapped-replay", "Rivedi dall'inizio")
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

    /// The report has nothing to tell yet: one calm slide, with Kaki waiting.
    fn empty_slide(&self, ink: Ink) -> AnyElement {
        let side = self.s(400.0);
        let left = div()
            .w(dp(self.s(700.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(self.s(S5)))
            .child(self.statement("Ascolta un po' di musica e torna qui", 104.0, ink.text))
            .child(self.body_text(
                "Il tuo Wrapped nasce dagli ascolti dell'anno: niente numeri finché non ce ne sono.",
                22.0,
                ink.text,
            ));
        let right = div()
            .size(dp(side))
            .rounded_full()
            .bg(md::c(ink.look.planes.pool))
            .flex()
            .items_center()
            .justify_center()
            .child(
                gpui::img(crate::md::brand::dj_character(false))
                    .size(dp(side * 0.84))
                    .object_fit(gpui::ObjectFit::Contain),
            );
        self.split(left, right).into_any_element()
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
        let report = Arc::clone(&self.report);
        let ink = Ink::of(world_of(&report, self.slide, cx));
        let leaving = self.leaving.filter(|_| !empty).map(|ix| ix.min(SLIDE_COUNT - 1));
        let leaving_ink = leaving.map(|gone| Ink::of(world_of(&report, gone, cx)));

        let mut root = div()
            .id("wrapped-page")
            .key_context("WrappedPage")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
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
                        .on_press(cx.listener(|this, _: &ClickEvent, _, cx| this.prev_slide(cx))),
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
                        .on_press(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx))),
                );
        }

        // The slide that is leaving, drawn as it stood once fully arrived: it goes while the new colour comes.
        let base_enter = self.enter_ms;
        let outgoing = leaving.map(|gone| {
            self.enter_ms = ENTRANCE_END_MS;
            let element = self.render_slide(SLIDES[gone], 1.0, leaving_ink.unwrap_or(ink), cx);
            self.enter_ms = base_enter;
            element
        });
        let incoming = if empty { self.empty_slide(ink) } else { self.render_slide(slide, enter_t, ink, cx) };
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
                .child(self.edition(ink))
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(self.close_key(cx)),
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

/// The listener is hearing something, or is about to: the story does not take its place.
fn something_playing(state: &PlaybackState) -> bool {
    matches!(state, PlaybackState::Playing | PlaybackState::Loading { .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_story_never_takes_the_place_of_what_is_heard() {
        assert!(something_playing(&PlaybackState::Playing));
        assert!(something_playing(&PlaybackState::Loading { track_id: Uuid::nil() }));
        assert!(!something_playing(&PlaybackState::Stopped));
        assert!(!something_playing(&PlaybackState::Paused));
    }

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
    fn slides_cross_fade() {
        assert_eq!(fade_progress(0.0), 0.0);
        assert_eq!(fade_progress(FADE_MS), 1.0);
        assert!(fade_progress(FADE_MS / 2.0) > 0.5);
    }

    #[test]
    fn neighbours_are_never_in_the_same_world_and_the_first_ones_keep_theirs() {
        for asked in [[None; SLIDE_COUNT], [Some(4); SLIDE_COUNT], [Some(1); SLIDE_COUNT]] {
            let worlds = slide_worlds(asked);
            assert!(worlds.windows(2).all(|pair| pair[0] != pair[1]), "{worlds:?}");
        }
        let mut asked = [Some(2); SLIDE_COUNT];
        asked[5] = Some(7);
        let worlds = slide_worlds(asked);
        assert_eq!((worlds[3], worlds[5]), (2, 7), "the first artist's and the first song's");
    }

    #[test]
    fn the_suns_are_as_large_as_the_plays_and_stay_in_the_room() {
        assert_eq!(suns([0; 4], 1000.0, 20.0, 100.0, 300.0), [0.0; 4]);
        let across = suns([100, 25, 0, 400], 2000.0, 20.0, 100.0, 300.0);
        assert_eq!(across[3], 300.0);
        assert!((across[0] - 150.0).abs() < 0.01, "a quarter of the plays is half as wide");
        assert_eq!(across[2], 0.0);
        let tight = suns([10; 4], 1000.0, 20.0, 100.0, 300.0);
        assert!(tight.iter().sum::<f32>() + 60.0 <= 1000.0 && tight[0] > 200.0, "{tight:?}");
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
    fn counters_stay_in_their_range() {
        assert_eq!(scaled_count(240, 0.0), 0);
        assert_eq!(scaled_count(240, 0.5), 120);
        assert_eq!(scaled_count(240, 1.0), 240);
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
