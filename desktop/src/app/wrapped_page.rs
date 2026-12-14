//! «Psytify Wrapped» (`Page::Wrapped`, Expressive intensity): 8 interactive full-canvas story
//! slides celebrating the listener's year in music, with top segmented progress bar, auto-advance
//! timer (pausing on hover, manual toggle, or reduced motion), keyboard (`←`, `→`, `Space`, `Esc`)
//! and side-zone click navigation, Top Track #1 soundtrack playback with Mute/Unmute, and Finale
//! actions to create the Wrapped playlist or export a PNG poster via `render_wrapped_poster`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, PathBuilder, Pixels,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, fill, point,
    px, size,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::snapshot::{PlaybackView, WrappedReport};
use psytify_core::wrapped::render_wrapped_poster;
use psytify_design::identity;
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::{
    BODY, DISPLAY, METADATA, NUMERIC, PAGE_TITLE, SECTION_TITLE, TRACK_TITLE,
};
use psytify_design::sprite;
use psytify_design::tokens::motion::ease_out;
use uuid::Uuid;

use super::track_list::{RowText, download_command, download_state, now_playing, plays, with_links};
use super::track_menu::TrackMenu;
use super::{Page, PageEvent};
use crate::actions::TogglePlay;
use crate::components::badge::Badge;
use crate::components::badge::BadgeKind;
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::frame::Frame;
use crate::components::icon_button::IconButton;
use crate::components::indicators::PlayState;
use crate::components::overlay::EmptyState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::tile::Cover;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::anim::request_refresh;
use crate::md::icons::{self, Icon};
use crate::md::moonlit::HERO_TITLE;
use crate::md::tint::Tinted;
use crate::motion;
use crate::notices::Notice;
use crate::theme::{IdText, dp, md, r, to_dp};

/// Total number of story slides.
pub const SLIDE_COUNT: usize = 8;
/// Auto-advance duration per slide.
pub const SLIDE_DURATION: Duration = Duration::from_millis(6500);
/// Refresh step for the progress bar while playing.
const PROGRESS_STEP_MS: u64 = 33;
/// Maximum content width inside the expressive story stage.
const STAGE_MAX_W: f32 = 820.0;

/// Next slide index, clamped at the finale. Pure.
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

/// Horizontal ranking bar fraction for artist plays relative to `max_plays` and entrance `progress`. Pure.
pub fn bar_fraction(plays: u32, max_plays: u32, progress: f32) -> f32 {
    if max_plays == 0 || plays == 0 {
        return 0.0;
    }
    let ratio = (f64::from(plays) / f64::from(max_plays)).clamp(0.0, 1.0) as f32;
    (ratio * progress.clamp(0.0, 1.0)).clamp(0.04, 1.0)
}

/// Formats peak listening hour (`0..=23`) as `"22:00"`, or `"—"` when absent. Pure.
pub fn format_peak_hour(hour: Option<u8>) -> String {
    match hour {
        Some(h) if h < 24 => format!("{h:02}:00"),
        _ => "—".to_owned(),
    }
}

/// Formats total minutes as `"42 h 15 min"` / `"35 min"`. Pure.
pub fn format_hours_minutes(minutes: u64) -> String {
    format::total(minutes.saturating_mul(60_000))
}

/// Subtle header/kicker for each slide. Pure.
pub fn slide_kicker(slide: usize, year: u32) -> SharedString {
    match slide {
        0 => format!("PSYTIFY WRAPPED · {year}").into(),
        1 => "01 · IL TUO TEMPO".into(),
        2 => "02 · ARTISTA #1".into(),
        3 => "03 · TOP 5 ARTISTI".into(),
        4 => "04 · IL TUO INNO".into(),
        5 => "05 · TOP 5 BRANI".into(),
        6 => "06 · AURA E QUALITÀ".into(),
        _ => format!("07 · RIEPILOGO {year}").into(),
    }
}

pub struct WrappedPage {
    core: Entity<CoreModel>,
    report: Arc<WrappedReport>,
    playback: Arc<PlaybackView>,
    downloads: Arc<psytify_core::snapshot::DownloadsView>,
    liked: Arc<std::collections::HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    top_texts: Vec<RowText>,
    slide: usize,
    slide_started: Instant,
    slide_elapsed: Duration,
    last_tick: Option<Instant>,
    manual_paused: bool,
    hover_paused: bool,
    soundtrack_started: bool,
    playlist_created: bool,
    saving_poster: bool,
    tinted: Tinted,
    frame: Frame,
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
        let report = Arc::clone(&snapshot.wrapped);
        let top_texts = report.top_tracks.iter().take(5).map(|t| RowText::of(&t.track)).collect();
        let mut page = Self {
            now: now_playing(&snapshot.playback),
            playback: Arc::clone(&snapshot.playback),
            downloads: Arc::clone(&snapshot.downloads),
            liked: core.read(cx).liked(),
            report,
            top_texts,
            slide: 0,
            slide_started: Instant::now(),
            slide_elapsed: Duration::ZERO,
            last_tick: None,
            manual_paused: false,
            hover_paused: false,
            soundtrack_started: false,
            playlist_created: false,
            saving_poster: false,
            tinted: Tinted::new(),
            frame: Frame::default(),
            spot: PlayingSpot::new(),
            focus: cx.focus_handle(),
            focus_on_enter: false,
            core,
            _changes: changes,
        };
        page.follow_cover(cx);
        page
    }

    /// Called by `Shell` when opening the Wrapped page.
    pub fn enter(&mut self, _rise: bool, cx: &mut Context<Self>) {
        self.core.read(cx).library(LibraryCmd::RefreshWrapped);
        self.reset_story();
        self.focus_on_enter = true;
        self.soundtrack_started = false;
        self.maybe_start_soundtrack(cx);
        cx.notify();
    }

    /// Restarts the story from Slide 1.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.reset_story();
        self.maybe_start_soundtrack(cx);
        cx.notify();
    }

    fn reset_story(&mut self) {
        let now = Instant::now();
        self.slide = 0;
        self.slide_started = now;
        self.slide_elapsed = Duration::ZERO;
        self.last_tick = Some(now);
        self.manual_paused = false;
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame != self.frame {
            self.frame = frame;
            cx.notify();
        }
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut dirty = false;

        if !Arc::ptr_eq(&snapshot.wrapped, &self.report) {
            self.report = Arc::clone(&snapshot.wrapped);
            self.top_texts = self.report.top_tracks.iter().take(5).map(|t| RowText::of(&t.track)).collect();
            self.follow_cover(cx);
            self.maybe_start_soundtrack(cx);
            dirty = true;
        }
        if changed.playback && !Arc::ptr_eq(&snapshot.playback, &self.playback) {
            self.playback = Arc::clone(&snapshot.playback);
            self.now = now_playing(&self.playback);
            dirty = true;
        }
        if changed.downloads && !Arc::ptr_eq(&snapshot.downloads, &self.downloads) {
            self.downloads = Arc::clone(&snapshot.downloads);
            dirty = true;
        }
        if changed.library {
            let liked = core.read(cx).liked();
            if !Arc::ptr_eq(&liked, &self.liked) {
                self.liked = liked;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    fn follow_cover(&mut self, cx: &mut Context<Self>) {
        let cover = self
            .report
            .top_artists
            .first()
            .and_then(|a| a.cover_url.as_deref())
            .or_else(|| self.report.top_tracks.first().and_then(|t| t.track.cover_url.as_deref()));
        self.tinted.follow(cover, &self.core, |this| &mut this.tinted, cx);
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
            self.slide = clamped;
            self.slide_started = now;
            self.slide_elapsed = Duration::ZERO;
            self.last_tick = Some(now);
            cx.notify();
        }
    }

    fn next_slide(&mut self, cx: &mut Context<Self>) {
        let next = next_slide_index(self.slide);
        self.go_to_slide(next, cx);
    }

    fn prev_slide(&mut self, cx: &mut Context<Self>) {
        let prev = prev_slide_index(self.slide);
        self.go_to_slide(prev, cx);
    }

    fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.manual_paused = !self.manual_paused;
        self.last_tick = if self.manual_paused { None } else { Some(Instant::now()) };
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.core.read(cx).playback(PlaybackCmd::ToggleMute);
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
        self.playlist_created = true;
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

        cx.spawn(async move |this, cx| {
            let png_result = cx.background_spawn(async move { render_wrapped_poster(&report) }).await;
            let bytes = match png_result {
                Ok(bytes) => bytes,
                Err(err) => {
                    this.update(cx, |page, cx| {
                        page.saving_poster = false;
                        cx.emit(PageEvent::Notice(Notice::error(format!(
                            "Impossibile creare il poster: {err}"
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
                        "Poster salvato in {}",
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

    fn play_track_at(&self, ix: usize, cx: &App) {
        let tracks: Arc<[Track]> = self.report.top_tracks.iter().take(5).map(|t| t.track.clone()).collect();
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

    fn top_bar(&self, progress: f32, paused: bool, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let segments = (0..SLIDE_COUNT).map(|ix| {
            let fill_t = segment_fill(ix, self.slide, progress);
            let bar_color =
                if ix <= self.slide { md::c(scheme.primary) } else { md::alpha(scheme.on_surface, 0.16) };
            div()
                .id(("wrapped-seg", ix))
                .flex_1()
                .h(dp(4.0))
                .rounded(r(identity::shape::PILL))
                .bg(md::alpha(scheme.on_surface, 0.14))
                .overflow_hidden()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.go_to_slide(ix, cx);
                }))
                .child(
                    div().h_full().w(gpui::relative(fill_t)).rounded(r(identity::shape::PILL)).bg(bar_color),
                )
        });

        let pause_icon = if paused { sprite::ICON_PLAY } else { sprite::ICON_PAUSE };
        let pause_tip = if paused { "Riprendi avanzamento" } else { "Metti in pausa" };
        let mute_icon = if self.playback.muted { sprite::ICON_MUTE } else { sprite::ICON_VOLUME };
        let mute_tip = if self.playback.muted { "Riattiva audio" } else { "Disattiva audio" };

        let controls = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(dp(S4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(S3))
                    .child(
                        IconButton::new("wrapped-back", sprite::ICON_CHEVRON_LEFT)
                            .soft()
                            .tooltip("Torna indietro", Some("Esc"))
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                cx.emit(PageEvent::Up(Page::Home));
                            })),
                    )
                    .child(
                        div()
                            .id_type(METADATA)
                            .text_color(md::c(scheme.primary))
                            .child(slide_kicker(self.slide, self.report.year)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(S2))
                    .child(
                        div()
                            .id_type(NUMERIC)
                            .text_color(md::c(scheme.on_surface_variant))
                            .pr(dp(S2))
                            .child(format!("{} / {SLIDE_COUNT}", self.slide + 1)),
                    )
                    .child(
                        IconButton::new("wrapped-prev", sprite::ICON_CHEVRON_LEFT)
                            .soft()
                            .disabled(self.slide == 0)
                            .tooltip("Slide precedente", Some("←"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.prev_slide(cx))),
                    )
                    .child(
                        IconButton::new("wrapped-pause", pause_icon)
                            .soft()
                            .selected(paused)
                            .tooltip(pause_tip, Some("Spazio"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_pause(cx))),
                    )
                    .child(
                        IconButton::new("wrapped-mute", mute_icon)
                            .soft()
                            .selected(self.playback.muted)
                            .tooltip(mute_tip, None)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_mute(cx))),
                    )
                    .child(
                        IconButton::new("wrapped-next", sprite::ICON_CHEVRON_RIGHT)
                            .soft()
                            .disabled(self.slide + 1 >= SLIDE_COUNT)
                            .tooltip("Slide successiva", Some("→"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx))),
                    ),
            );

        div()
            .w_full()
            .max_w(dp(STAGE_MAX_W))
            .flex()
            .flex_col()
            .gap(dp(S4))
            .child(div().w_full().flex().items_center().gap(dp(S2)).children(segments))
            .child(controls)
            .into_any_element()
    }

    fn render_slide(&self, enter_t: f32, cx: &mut Context<Self>) -> AnyElement {
        match self.slide {
            0 => self.slide_intro(enter_t, cx),
            1 => self.slide_total_time(enter_t),
            2 => self.slide_top_artist(enter_t, cx),
            3 => self.slide_top_5_artists(enter_t, cx),
            4 => self.slide_top_track(enter_t, cx),
            5 => self.slide_top_5_tracks(cx),
            6 => self.slide_aura_quality(enter_t),
            _ => self.slide_finale(cx),
        }
    }

    /// Slide 1: Intro ("Il tuo Psytify Wrapped 2026", animated entrance).
    fn slide_intro(&self, enter_t: f32, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let accent = md::c(scheme.primary);
        let year = self.report.year;
        let ring_canvas = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                paint_concentric_emblem(window, bounds, accent, enter_t);
            },
        )
        .size(dp(180.0));

        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(dp(S5))
            .child(
                div()
                    .relative()
                    .size(dp(180.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ring_canvas)
                    .child(Icon::new(icons::INSIGHTS, accent).size(42.0)),
            )
            .child(div().id_type(METADATA).text_color(accent).child(format!("EDIZIONE {year}")))
            .child(
                div()
                    .id_type(DISPLAY)
                    .text_size(dp(HERO_TITLE))
                    .line_height(dp(60.0))
                    .text_color(md::c(scheme.on_surface))
                    .child(format!("Il tuo Psytify Wrapped {year}")),
            )
            .child(div().max_w(dp(520.0)).id_type(BODY).text_color(md::c(scheme.on_surface_variant)).child(
                "I brani che ti hanno accompagnato, gli artisti più vicini e le tue atmosfere dell'anno.",
            ))
            .child(
                div().pt(dp(S3)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
                    Button::new("wrapped-start-btn", "Scopri il tuo anno")
                        .primary()
                        .large()
                        .icon(sprite::ICON_CHEVRON_RIGHT)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx))),
                ),
            )
            .into_any_element()
    }

    /// Slide 2: Total Listening Time.
    fn slide_total_time(&self, enter_t: f32) -> AnyElement {
        let scheme = md::scheme();
        let minutes = scaled_count(self.report.total_minutes, enter_t);
        let plays = scaled_count(self.report.total_plays, enter_t);
        let tracks = scaled_count(self.report.unique_tracks as u64, enter_t);
        let artists = scaled_count(self.report.unique_artists as u64, enter_t);
        let hours_text = format_hours_minutes(self.report.total_minutes);

        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(dp(S6))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(S2))
                    .child(
                        div()
                            .id_type(NUMERIC)
                            .text_size(dp(64.0))
                            .line_height(dp(72.0))
                            .text_color(md::c(scheme.on_surface))
                            .child(format!("{minutes} min")),
                    )
                    .child(
                        div()
                            .id_type(SECTION_TITLE)
                            .text_color(md::c(scheme.primary))
                            .child(format!("Pari a {hours_text} di musica")),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(3)
                    .gap(dp(S4))
                    .child(stat_card("Ascolti totali", plays.to_string()))
                    .child(stat_card("Brani diversi", tracks.to_string()))
                    .child(stat_card("Artisti unici", artists.to_string())),
            )
            .into_any_element()
    }

    /// Slide 3: Top Artist #1.
    fn slide_top_artist(&self, enter_t: f32, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let Some(artist) = self.report.top_artists.first() else {
            return slide_placeholder("Nessun artista registrato quest'anno.");
        };

        let artist_id = artist.id;
        let can_open = !artist_id.is_nil();
        let plays_text = format!("{} ascolti · {}% del tuo anno", artist.plays, artist.share_percent);
        let portrait_side = 196.0;
        let accent = md::c(scheme.primary);

        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(dp(S5))
            .child(
                div()
                    .relative()
                    .size(dp(portrait_side + 24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                paint_halo_ring(window, bounds, accent, enter_t);
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        Cover::new(portrait_side)
                            .circle()
                            .url(artist.cover_url.clone().map(SharedString::from)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(S2))
                    .child(
                        div()
                            .id_type(DISPLAY)
                            .text_color(md::c(scheme.on_surface))
                            .child(artist.name.clone()),
                    )
                    .child(div().id_type(NUMERIC).text_color(md::c(scheme.primary)).child(plays_text))
                    .children(artist.top_track.as_ref().map(|track| {
                        div()
                            .id_type(BODY)
                            .text_color(md::c(scheme.on_surface_variant))
                            .child(format!("Brano più ascoltato: {track}"))
                    })),
            )
            .children(can_open.then(|| {
                div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
                    Button::new("wrapped-open-top-artist", "Apri pagina artista")
                        .secondary()
                        .icon(sprite::ICON_ACCOUNT)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::Open(Page::Artist(artist_id)));
                        })),
                )
            }))
            .into_any_element()
    }

    /// Slide 4: Top 5 Artists (circular portraits + animated horizontal bar ranking).
    fn slide_top_5_artists(&self, enter_t: f32, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let top5: Vec<_> = self.report.top_artists.iter().take(5).collect();
        if top5.is_empty() {
            return slide_placeholder("Ascolta qualche artista per vedere la tua classifica.");
        }
        let max_plays = top5.first().map_or(1, |a| a.plays.max(1));

        let rows = top5.into_iter().enumerate().map(|(ix, artist)| {
            let frac = bar_fraction(artist.plays, max_plays, enter_t);
            let artist_id = artist.id;
            let can_open = !artist_id.is_nil();
            let mut row = div()
                .id(("wrapped-top-artist", ix))
                .w_full()
                .px(dp(S4))
                .py(dp(S3))
                .rounded(r(identity::shape::TILE))
                .bg(md::alpha(scheme.on_surface, if ix == 0 { 0.07 } else { 0.04 }))
                .flex()
                .items_center()
                .gap(dp(S4))
                .child(
                    div()
                        .w(dp(28.0))
                        .id_type(NUMERIC)
                        .text_color(if ix == 0 {
                            md::c(scheme.primary)
                        } else {
                            md::c(scheme.on_surface_variant)
                        })
                        .child(format!("#{:02}", ix + 1)),
                )
                .child(Cover::new(44.0).circle().url(artist.cover_url.clone().map(SharedString::from)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(S2))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(dp(S3))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .id_type(TRACK_TITLE)
                                        .text_color(md::c(scheme.on_surface))
                                        .child(artist.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .id_type(NUMERIC)
                                        .text_color(md::c(scheme.on_surface_variant))
                                        .child(format!(
                                            "{} ascolti · {}%",
                                            artist.plays, artist.share_percent
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(dp(6.0))
                                .rounded(r(identity::shape::PILL))
                                .bg(md::alpha(scheme.on_surface, 0.10))
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(frac))
                                        .rounded(r(identity::shape::PILL))
                                        .bg(if ix == 0 {
                                            md::c(scheme.primary)
                                        } else {
                                            md::alpha(scheme.primary, 0.72)
                                        }),
                                ),
                        ),
                );
            if can_open {
                row = row
                    .cursor_pointer()
                    .hover(|s| s.bg(md::alpha(scheme.on_surface, 0.10)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Artist(artist_id)));
                    }));
            }
            row
        });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S3))
            .child(
                div()
                    .id_type(PAGE_TITLE)
                    .text_color(md::c(scheme.on_surface))
                    .pb(dp(S2))
                    .child("I tuoi 5 artisti dell'anno"),
            )
            .children(rows)
            .into_any_element()
    }

    /// Slide 5: Top Track #1 ("Il tuo inno", hero cover, plays, minutes).
    fn slide_top_track(&self, enter_t: f32, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let Some(entry) = self.report.top_tracks.first() else {
            return slide_placeholder("Nessun brano registrato quest'anno.");
        };
        let track = &entry.track;
        let is_playing = self.now.is_some_and(|(id, st)| id == track.id && st == PlayState::Playing);
        let cover_side = 216.0;
        let _ = enter_t;

        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(dp(S5))
            .child(div().id_type(METADATA).text_color(md::c(scheme.primary)).child("IL TUO INNO"))
            .child(
                Cover::new(cover_side)
                    .radius(identity::shape::HERO)
                    .url(track.cover_url.clone().map(SharedString::from)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(S2))
                    .child(
                        div()
                            .id_type(DISPLAY)
                            .text_color(md::c(scheme.on_surface))
                            .child(track.title.clone()),
                    )
                    .child(
                        div()
                            .id_type(SECTION_TITLE)
                            .text_color(md::c(scheme.on_surface_variant))
                            .child(track.artist.name.clone()),
                    )
                    .child(
                        div()
                            .id_type(NUMERIC)
                            .text_color(md::c(scheme.primary))
                            .child(format!("{} ascolti · {} min totali", entry.plays, entry.minutes)),
                    ),
            )
            .child(
                div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
                    Button::new(
                        "wrapped-play-anthem",
                        if is_playing { "Metti in pausa" } else { "Riproduci inno" },
                    )
                    .primary()
                    .large()
                    .icon(if is_playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.play_track_at(0, cx);
                    })),
                ),
            )
            .into_any_element()
    }

    /// Slide 6: Top 5 Tracks (playable rows with covers & play counts).
    fn slide_top_5_tracks(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let top5: Vec<_> = self.report.top_tracks.iter().take(5).collect();
        if top5.is_empty() {
            return slide_placeholder("Ascolta qualche brano per scoprire i tuoi preferiti.");
        }

        let wide = self.frame.inner >= 640.0;
        let rows = top5.into_iter().enumerate().filter_map(|(ix, entry)| {
            let text = self.top_texts.get(ix)?;
            let track = &entry.track;
            let data = TrackData {
                index: u32::try_from(ix + 1).unwrap_or(u32::MAX),
                title: text.title.clone(),
                artist: text.artist.clone(),
                album: format!("{} ascolti", entry.plays).into(),
                duration: text.duration.clone(),
                liked: self.liked.contains(&track.id),
                download: download_state(&self.downloads, track),
                available: true,
                cover_url: text.cover_url.clone(),
            };
            let liked_track = track.clone();
            let dl_track = track.clone();
            let menu_track = track.clone();
            let mut row = TrackRow::new(("wrapped-top-track", ix), data)
                .soft()
                .show_album(wide)
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if plays(event) {
                        this.play_track_at(ix, cx);
                    }
                }))
                .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).library(LibraryCmd::ToggleLike(liked_track.clone()));
                }))
                .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).downloads(download_command(&this.downloads, &dl_track));
                }))
                .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                        track: menu_track.clone(),
                        at: event.position(),
                        from_playlist: None,
                    })));
                }));
            row = with_links(row, track, cx);
            if let Some((id, state)) = self.now
                && id == track.id
            {
                row = row.playing_at(state, &self.spot);
            }
            Some(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(row))
        });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S2))
            .child(
                div()
                    .id_type(PAGE_TITLE)
                    .text_color(md::c(scheme.on_surface))
                    .pb(dp(S2))
                    .child("I 5 brani più ascoltati"),
            )
            .children(rows)
            .into_any_element()
    }

    /// Slide 7: Listening Aura & Audio Quality.
    fn slide_aura_quality(&self, enter_t: f32) -> AnyElement {
        let scheme = md::scheme();
        let aura = self.report.aura;
        let peak = format_peak_hour(self.report.time_profile.peak_hour);
        let period = self.report.time_profile.period_label();
        let offline_label = format!(
            "{} · {}",
            format::tracks(self.report.offline_tracks),
            format::size(self.report.offline_bytes)
        );
        let lossless_pct = self.report.lossless_percent;
        let accent = md::c(scheme.primary);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S5))
            .child(
                Card::new().soft().child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S5))
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .size(dp(84.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    canvas(
                                        |_, _, _| (),
                                        move |bounds, (), window, _| {
                                            paint_concentric_emblem(window, bounds, accent, enter_t);
                                        },
                                    )
                                    .absolute()
                                    .size_full(),
                                )
                                .child(Icon::new(icons::GRAPHIC_EQ, accent).size(28.0)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(dp(S2))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(dp(S2))
                                        .child(Badge::new("AURA D'ASCOLTO", BadgeKind::Quality)),
                                )
                                .child(
                                    div()
                                        .id_type(PAGE_TITLE)
                                        .text_color(md::c(scheme.on_surface))
                                        .child(aura.label()),
                                )
                                .child(
                                    div()
                                        .id_type(BODY)
                                        .text_color(md::c(scheme.on_surface_variant))
                                        .child(aura.description()),
                                ),
                        ),
                ),
            )
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(3)
                    .gap(dp(S4))
                    .child(
                        Card::new().soft().child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(dp(S2))
                                .child(
                                    div()
                                        .id_type(METADATA)
                                        .text_color(md::c(scheme.on_surface_variant))
                                        .child("QUALITÀ LOSSLESS FLAC"),
                                )
                                .child(
                                    div()
                                        .id_type(PAGE_TITLE)
                                        .text_color(md::c(scheme.on_surface))
                                        .child(format!("{lossless_pct}%")),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(dp(6.0))
                                        .rounded(r(identity::shape::PILL))
                                        .bg(md::alpha(scheme.on_surface, 0.10))
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(
                                                    (f32::from(lossless_pct) / 100.0) * enter_t,
                                                ))
                                                .rounded(r(identity::shape::PILL))
                                                .bg(accent),
                                        ),
                                ),
                        ),
                    )
                    .child(stat_card(&format!("Ora di punta ({period})"), peak))
                    .child(stat_card("Raccolta offline", offline_label)),
            )
            .into_any_element()
    }

    /// Slide 8: Finale Summary Poster Card + actions.
    fn slide_finale(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let top_artist = self.report.top_artists.first().map_or("—", |a| a.name.as_str());
        let top_track = self.report.top_tracks.first().map_or("—", |t| t.track.title.as_str());
        let top_cover = self
            .report
            .top_tracks
            .first()
            .and_then(|t| t.track.cover_url.clone())
            .or_else(|| self.report.top_artists.first().and_then(|a| a.cover_url.clone()));

        let poster_card = Card::new().soft().child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(dp(S5))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(dp(S4))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(dp(S1))
                                .child(
                                    div()
                                        .id_type(METADATA)
                                        .text_color(md::c(scheme.primary))
                                        .child(format!("PSYTIFY WRAPPED {}", self.report.year)),
                                )
                                .child(
                                    div()
                                        .id_type(PAGE_TITLE)
                                        .text_color(md::c(scheme.on_surface))
                                        .child("Il tuo riepilogo dell'anno"),
                                ),
                        )
                        .child(
                            Cover::new(72.0)
                                .radius(identity::shape::TILE)
                                .url(top_cover.map(SharedString::from)),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .grid()
                        .grid_cols(2)
                        .gap(dp(S4))
                        .child(poster_row("Artista #1", top_artist))
                        .child(poster_row("Brano #1", top_track))
                        .child(poster_row(
                            "Tempo d'ascolto",
                            &format!(
                                "{} min ({})",
                                self.report.total_minutes,
                                format_hours_minutes(self.report.total_minutes)
                            ),
                        ))
                        .child(poster_row(
                            "Aura e fedeltà",
                            &format!(
                                "{} · {}% Lossless",
                                self.report.aura.label(),
                                self.report.lossless_percent
                            ),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(dp(S2))
                        .child(div().id_type(METADATA).text_color(md::c(scheme.on_surface_variant)).child(
                            format!(
                                "{} ASCOLTI · {} BRANI · {} ARTISTI",
                                self.report.total_plays,
                                self.report.unique_tracks,
                                self.report.unique_artists
                            ),
                        ))
                        .child(
                            div()
                                .id_type(METADATA)
                                .text_color(md::c(scheme.primary))
                                .child("MUSIC.PSYMARIUX.DEV"),
                        ),
                ),
        );

        let playlist_label = if self.playlist_created { "Playlist creata" } else { "Crea Playlist Wrapped" };
        let actions = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap(dp(S3))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("wrapped-create-playlist", playlist_label)
                    .primary()
                    .large()
                    .icon(if self.playlist_created { sprite::ICON_CHECK } else { sprite::ICON_PLUS })
                    .disabled(self.playlist_created)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.create_wrapped_playlist(cx);
                    })),
            )
            .child(
                Button::new("wrapped-save-poster", "Salva Poster (PNG)")
                    .secondary()
                    .large()
                    .icon(sprite::ICON_DOWNLOAD)
                    .loading(self.saving_poster)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.save_poster_png(cx);
                    })),
            )
            .child(Button::new("wrapped-replay", "Rivedi").ghost().large().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.reset(cx);
                },
            )));

        div().w_full().flex().flex_col().gap(dp(S5)).child(poster_card).child(actions).into_any_element()
    }
}

impl Render for WrappedPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.spot.clear();
        if self.focus_on_enter {
            self.focus_on_enter = false;
            window.focus(&self.focus, cx);
        }

        let scheme = md::scheme();
        let now = Instant::now();
        let paused = self.is_paused(cx);

        if !self.report.is_empty() && !paused && self.slide + 1 < SLIDE_COUNT {
            if let Some(last) = self.last_tick {
                self.slide_elapsed = self.slide_elapsed.saturating_add(now.saturating_duration_since(last));
            }
            self.last_tick = Some(now);
            if self.slide_elapsed >= SLIDE_DURATION {
                self.slide = next_slide_index(self.slide);
                self.slide_elapsed = Duration::ZERO;
                self.slide_started = now;
            }
            request_refresh(window, cx, PROGRESS_STEP_MS);
        } else {
            self.last_tick = None;
        }

        let enter_t = self.entrance_progress(now, cx);
        if enter_t < 1.0 {
            window.request_animation_frame();
        }

        let slide_progress = if self.slide + 1 >= SLIDE_COUNT {
            1.0
        } else {
            (self.slide_elapsed.as_secs_f32() / SLIDE_DURATION.as_secs_f32()).clamp(0.0, 1.0)
        };

        let tint = self.tinted.tint(window);
        let wash = md::alpha(tint.glow, 0.22);

        let mut root = div()
            .id("wrapped-page")
            .key_context("WrappedPage")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(md::window())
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
                        cx.emit(PageEvent::Up(Page::Home));
                        cx.stop_propagation();
                    }
                    _ => {}
                },
            ))
            .child(
                canvas(
                    {
                        let entity = cx.entity().downgrade();
                        let current = self.frame;
                        move |bounds, window, cx| {
                            let next =
                                Frame::of(to_dp(bounds.size.width), to_dp(window.viewport_size().width));
                            if next != current {
                                cx.defer(move |cx| {
                                    entity.update(cx, |this, cx| this.set_frame(next, cx)).ok();
                                });
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );

        if self.report.is_empty() {
            return root
                .items_center()
                .justify_center()
                .px(dp(self.frame.margin))
                .child(
                    EmptyState::crate_(
                        "Ascolta qualche brano per sbloccare il tuo Wrapped!",
                        "Quando inizi ad ascoltare la tua musica preferita, qui troverai il racconto completo del tuo anno.",
                    )
                    .action(
                        Button::new("wrapped-empty-home", "Esplora la Home")
                            .primary()
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                cx.emit(PageEvent::Open(Page::Home));
                            })),
                    ),
                );
        }

        // Subtle cover-derived expressive wash over the dark canvas.
        root = root.child(div().absolute().top_0().left_0().size_full().bg(wash));

        // Left & right click zones for effortless story navigation.
        let left_zone = div()
            .id("wrapped-zone-prev")
            .absolute()
            .top(dp(96.0))
            .bottom(dp(36.0))
            .left_0()
            .w(gpui::relative(0.18))
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.prev_slide(cx)));

        let right_zone = div()
            .id("wrapped-zone-next")
            .absolute()
            .top(dp(96.0))
            .bottom(dp(36.0))
            .right_0()
            .w(gpui::relative(0.18))
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_slide(cx)));

        let rise_dp = (1.0 - enter_t) * 14.0;
        let body = div()
            .id("wrapped-story-card")
            .w_full()
            .max_w(dp(STAGE_MAX_W))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .justify_center()
            .relative()
            .top(dp(rise_dp))
            .opacity(enter_t)
            .on_hover(cx.listener(|this, hovering: &bool, _, cx| {
                this.hover_paused = *hovering;
                if *hovering {
                    this.last_tick = None;
                } else if !this.manual_paused {
                    this.last_tick = Some(Instant::now());
                }
                cx.notify();
            }))
            .child(self.render_slide(enter_t, cx));

        let hint = div()
            .id_type(METADATA)
            .text_color(md::c(scheme.on_surface_variant))
            .child("← / → CAMBIA SLIDE · SPAZIO PAUSA · ESC CHIUDI");

        root.child(
            div()
                .relative()
                .size_full()
                .px(dp(self.frame.margin))
                .py(dp(S5))
                .flex()
                .flex_col()
                .items_center()
                .justify_between()
                .gap(dp(S4))
                .child(self.top_bar(slide_progress, paused, cx))
                .child(body)
                .child(hint),
        )
        .child(left_zone)
        .child(right_zone)
    }
}

fn stat_card(label: &str, value: String) -> AnyElement {
    let scheme = md::scheme();
    Card::new()
        .soft()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .gap(dp(S1))
                .child(div().id_type(PAGE_TITLE).text_color(md::c(scheme.on_surface)).child(value))
                .child(
                    div()
                        .id_type(METADATA)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child(label.to_uppercase()),
                ),
        )
        .into_any_element()
}

fn poster_row(label: &str, value: &str) -> AnyElement {
    let scheme = md::scheme();
    div()
        .flex()
        .flex_col()
        .gap(dp(S1))
        .p(dp(S3))
        .rounded(r(identity::shape::M))
        .bg(md::alpha(scheme.on_surface, 0.04))
        .child(
            div().id_type(METADATA).text_color(md::c(scheme.on_surface_variant)).child(label.to_uppercase()),
        )
        .child(
            div()
                .id_type(TRACK_TITLE)
                .text_color(md::c(scheme.on_surface))
                .truncate()
                .child(value.to_owned()),
        )
        .into_any_element()
}

fn slide_placeholder(msg: &str) -> AnyElement {
    div()
        .w_full()
        .py(dp(S7))
        .flex()
        .items_center()
        .justify_center()
        .child(div().id_type(BODY).text_color(md::c(md::scheme().on_surface_variant)).child(msg.to_owned()))
        .into_any_element()
}

fn paint_concentric_emblem(window: &mut Window, bounds: Bounds<Pixels>, accent: Hsla, progress: f32) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let cx0 = f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0;
    let cy0 = f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0;
    let rings = [(0.46, 0.28), (0.36, 0.45), (0.25, 0.72)];
    for (scale, alpha) in rings {
        let r_px = side * scale * (0.85 + 0.15 * progress.clamp(0.0, 1.0));
        let diam = px(r_px * 2.0);
        let box_bounds = Bounds::centered_at(point(px(cx0), px(cy0)), size(diam, diam));
        let mut color = accent;
        color.a *= alpha;
        window.paint_quad(gpui::outline(box_bounds, color, gpui::BorderStyle::Solid).corner_radii(px(r_px)));
    }
    let core_r = side * 0.14;
    let mut core_bg = accent;
    core_bg.a *= 0.14;
    window.paint_quad(
        fill(Bounds::centered_at(point(px(cx0), px(cy0)), size(px(core_r * 2.0), px(core_r * 2.0))), core_bg)
            .corner_radii(px(core_r)),
    );
}

fn paint_halo_ring(window: &mut Window, bounds: Bounds<Pixels>, accent: Hsla, progress: f32) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let cx0 = f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0;
    let cy0 = f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0;
    let radius = side * 0.48;
    let mut track = accent;
    track.a *= 0.22;
    let diam = px(radius * 2.0);
    window.paint_quad(
        gpui::outline(
            Bounds::centered_at(point(px(cx0), px(cy0)), size(diam, diam)),
            track,
            gpui::BorderStyle::Solid,
        )
        .corner_radii(px(radius)),
    );
    let sweep = 350.0 * progress.clamp(0.0, 1.0);
    if sweep > 2.0 {
        let at = |deg: f32| {
            let rad = deg.to_radians();
            point(px(cx0 + radius * rad.cos()), px(cy0 + radius * rad.sin()))
        };
        let mut path = PathBuilder::stroke(px(2.5));
        path.move_to(at(-90.0));
        path.arc_to(point(px(radius), px(radius)), px(0.0), sweep > 180.0, true, at(-90.0 + sweep));
        if let Ok(path) = path.build() {
            window.paint_path(path, accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_navigation_clamps_to_story_bounds() {
        assert_eq!(prev_slide_index(0), 0);
        assert_eq!(prev_slide_index(3), 2);
        assert_eq!(next_slide_index(0), 1);
        assert_eq!(next_slide_index(SLIDE_COUNT - 1), SLIDE_COUNT - 1);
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
    }

    #[test]
    fn peak_hour_formats_cleanly() {
        assert_eq!(format_peak_hour(Some(22)), "22:00");
        assert_eq!(format_peak_hour(Some(4)), "04:00");
        assert_eq!(format_peak_hour(Some(25)), "—");
        assert_eq!(format_peak_hour(None), "—");
    }
}
