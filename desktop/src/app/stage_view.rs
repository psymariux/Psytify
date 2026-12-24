//! The stage (F, and the lyrics' «Ingrandisci»): the full-screen player (D-055). It takes everything under the title
//! bar.
//!
//! - The cover, whole and in its colours, flush in the top left corner; its light spills on the black beside it and
//!   follows the bass that is heard. Nothing is written on it. With the lyrics off it stands in the middle, with the
//!   light on both sides.
//! - Right of it: the synced lyrics (`LyricsView`, `Look::Stage`), the current line `text-primary` at the upper
//!   middle, the past ones dimmed, the coming ones fainter and softer the further they are.
//! - Foot row, under both: the title and the artist on the left; on the right lyrics on and off, the clip and the
//!   cover (with a clip on offer), and the lyric size. The transport, the seek line, the heart and the volume are the
//!   player bar's, which stays on screen under the stage (D-024); the full-screen clip (no bar) keeps its own copy of
//!   them in its auto-hiding controls.
//! - Top right: *Coda* (Q), *Impostazioni* (Ctrl+,), close (Esc).
//! - With a music video on offer (D-027) the video fills the stage once its first frame is there, under the `window`
//!   scrims, and the lyrics, the titles and the buttons stay on top; until then, and if it fails or is switched off,
//!   the cover is what shows.
//!
//! Entering and leaving: `Shell` eases a reveal from 0 to 1 (or back) in `MOTION_PANEL` and shares it
//! ([`Reveal`]); the stage fades in over the page while it moves. Reduced motion: a cut.
//!
//! The full-screen clip's seek line moves at frame rate while the track plays (`PositionTrack`); the lyrics are a
//! separate cached view with their own timer.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(feature = "video")]
use gpui::StatefulInteractiveElement;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StyleRefinement, Styled, Subscription, Task, Window, canvas, div,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::level::levels;
use psytify_core::player::{PlaybackState, Queue, Repeat as QueueRepeat};
use psytify_core::snapshot::PlaybackView;
use psytify_design::identity::{self, typography};
use psytify_design::sprite;
#[cfg(feature = "video")]
use psytify_design::tokens::motion::MOTION_FAST;
use uuid::Uuid;

use super::lyrics_view::{Look, LyricsView};
#[cfg(feature = "video")]
use super::media::slot_height;
use super::media::{Slot, media_slot};
use super::now_panel::NowTrack;
use crate::actions::{OpenSettings, ToggleQueue};
use crate::components::cover_head::{SPILL, SPILL_SHARE, spill};
use crate::components::icon_button::IconButton;
use crate::components::like_button::LikeButton;
use crate::components::player_control::{PlayerControl, Repeat, Transport};
use crate::components::progress::{PositionTrack, ProgressBar, fraction_of, seeker};
use crate::core_model::{Changed, CoreModel};
use crate::covers::Beside;
use crate::format;
use crate::md::icons::{ICON_ZOOM_IN, ICON_ZOOM_OUT};
use crate::theme::{IdText, dp, md, to_dp};
#[cfg(feature = "video")]
use crate::video::stage::{StageEvent as VideoEvent, Surface, VideoStage, Well};

/// The play pill's height on the stage (D-020: 1.4 times as wide), sized for the compact row of the foot.
const PLAY_SIDE: f32 = 44.0;
/// The foot block: a share of the width, between these.
const INFO_SHARE: f32 = 0.30;
const INFO_MIN: f32 = 360.0;
const INFO_MAX: f32 = 440.0;
/// The most of the width the cover takes; else it is as tall as the stage.
const ART_SHARE: f32 = 0.53;
/// The lyrics start this share of the cover past it, inside the end of its light, and under the toolbar; their
/// column is never wider than `LYRICS_MAX`, and takes the larger lines from `LYRICS_WIDE`.
const LYRICS_PAST: f32 = 0.12;
const LYRICS_TOP: f32 = 88.0;
const LYRICS_MAX: f32 = 760.0;
const LYRICS_WIDE: f32 = 480.0;
/// The foot row without the volume line: heart, transport (four 32 dp glyph buttons, the pill, their gaps),
/// the volume glyph and the row's gaps.
const ROW_FIXED: f32 = 32.0 + (4.0 * 32.0 + PLAY_SIDE * 1.4 + 4.0 * 12.0) + 32.0 + 4.0 + 2.0 * 12.0;
/// The volume line, at most; under `VOLUME_LEAST` it is left out (the glyph still mutes).
const VOLUME_MAX: f32 = 96.0;
const VOLUME_LEAST: f32 = 48.0;
/// How long the full-screen clip's controls stay after the last mouse move.
const OVERLAY_HIDE: Duration = Duration::from_secs(3);

/// The clip's darkening (`window` at these opacities). Left: the frames still read. Right: behind the lyrics, so the
/// current line keeps AA even on a white frame.
const SCRIM_LEFT: f32 = 0.45;
const SCRIM_RIGHT: f32 = 0.78;
/// The horizontal scrim goes from left to right between these shares of the width.
const RAMP_FROM: f32 = 0.30;
const RAMP_TO: f32 = 0.60;

/// The light beside the cover at no bass, how fast it follows it, and how often it is drawn.
const GLOW_REST: f32 = 0.20;
const GLOW_SMOOTH_S: f32 = 0.30;
const GLOW_STEP_MS: u64 = 66;

/// The reveal shared with `Shell`: 0 is the player bar, 1 the stage.
pub type Reveal = Rc<Cell<f32>>;

/// Where everything sits on a stage `width` x `height` dp. Pure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The margin to the window's edges.
    pub edge: f32,
    /// The foot block's width (title, seek, transport).
    pub info_w: f32,
    /// The volume line's width (0: left out).
    pub volume_w: f32,
    /// The cover, a square at the top: its side, and where it starts.
    pub art: f32,
    pub art_x: f32,
    /// The lyric column.
    pub lyrics_x: f32,
    pub lyrics_y: f32,
    pub lyrics_w: f32,
    pub lyrics_h: f32,
}

impl Layout {
    pub fn of(width: f32, height: f32, lyrics: bool) -> Self {
        let edge = if width >= 1200.0 { identity::space::S6 } else { identity::space::S5 };
        let info_w = (width * INFO_SHARE).clamp(INFO_MIN, INFO_MAX).min((width - 2.0 * edge).max(0.0));
        let spare = info_w - ROW_FIXED;
        let volume_w = if spare >= VOLUME_LEAST { spare.min(VOLUME_MAX) } else { 0.0 };
        let art = height.min(width * ART_SHARE).max(0.0).floor();
        let art_x = if lyrics { 0.0 } else { ((width - art) / 2.0).max(0.0).round() };
        let lyrics_x = (art * (1.0 + LYRICS_PAST) + identity::space::S6).round();
        let lyrics_w = (width - lyrics_x - edge).clamp(0.0, LYRICS_MAX);
        let lyrics_h = (height - LYRICS_TOP - identity::space::S5).max(0.0);
        Self { edge, info_w, volume_w, art, art_x, lyrics_x, lyrics_y: LYRICS_TOP, lyrics_w, lyrics_h }
    }
}

/// The 16:9 clip's size in a `width` x `height` dp box, centred on black. Pure.
#[cfg(feature = "video")]
fn letterbox(width: f32, height: f32) -> (f32, f32) {
    let w = width.min(height * 16.0 / 9.0).max(160.0);
    (w, slot_height(w, true))
}

/// The 16:9 box that covers a `width` x `height` dp stage: what the clip decodes at when it is the backdrop (the
/// frame is cropped to the stage). Pure.
#[cfg(feature = "video")]
fn covering_box(width: f32, height: f32) -> (f32, f32) {
    (width.max(height * 16.0 / 9.0), height.max(width * 9.0 / 16.0))
}

/// What the stage asks of the window.
pub enum StageViewEvent {
    Close,
    /// The Cover / Video switch.
    Video(bool),
    /// The full-screen clip on or off.
    #[cfg_attr(not(feature = "video"), allow(dead_code))]
    Full(bool),
}

impl EventEmitter<StageViewEvent> for StageView {}

#[cfg_attr(not(feature = "video"), allow(dead_code))]
pub struct StageView {
    core: Entity<CoreModel>,
    view: Arc<PlaybackView>,
    queue: Arc<Queue>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<NowTrack>,
    duration: Duration,
    lyrics: Entity<LyricsView>,
    open: bool,
    /// The lyrics in the right half (the toolbar's lyrics button); off, the cover takes their place.
    lyrics_on: bool,
    /// The lyric size the person chose (the toolbar's zoom button); `None` follows the column.
    large: Option<bool>,
    /// The lyrics are at their larger size.
    is_large: bool,
    /// The clip takes the cover's place (the person has not chosen the cover).
    video: bool,
    /// The clip is on offer: the setting «Videoclip al posto della copertina» is on and the track's video is a
    /// suitable one (D-027).
    offered: bool,
    /// The clip fills the stage (letterboxed on black, controls on top).
    full: bool,
    /// The full-screen controls show; they hide `OVERLAY_HIDE` after the last mouse move.
    overlay: bool,
    last_move: Instant,
    /// The single timer that hides the controls, alive only while they show.
    hide: Option<Task<()>>,
    reveal: Reveal,
    /// The stage's top-left corner in the window, measured in prepaint (for the clip's controls).
    origin: Rc<Cell<(f32, f32)>>,
    /// The position the full-screen clip's seek line draws at each frame.
    position: PositionTrack,
    /// Room kept at the foot of the window for the player bar, in dp (0 while the clip is alone in the window).
    inset_bottom: f32,
    /// The bass the light beside the cover follows (0 to 1), and the last time it was drawn.
    glow: f32,
    glowed: Option<Instant>,
    /// Elapsed and total, redone only when the second changes.
    times: (u64, SharedString, SharedString),
    #[cfg(feature = "video")]
    stage: Entity<VideoStage>,
    #[cfg(feature = "video")]
    spot: crate::video::stage::Spot,
    _subscriptions: Vec<Subscription>,
}

impl StageView {
    pub fn new(
        core: Entity<CoreModel>,
        reveal: Reveal,
        #[cfg(feature = "video")] stage: Entity<VideoStage>,
        cx: &mut Context<Self>,
    ) -> Self {
        let lyrics = cx.new(|cx| LyricsView::new(core.clone(), Look::Stage, cx));
        #[cfg_attr(not(feature = "video"), allow(unused_mut))]
        let mut subscriptions = vec![cx.subscribe(&core, |this, core, changed: &Changed, cx| {
            let mut dirty = false;
            if changed.playback {
                this.take_playback(&core, cx);
                dirty = true;
            }
            if changed.library {
                this.liked = core.read(cx).liked();
                dirty = true;
            }
            if dirty && this.open {
                cx.notify();
            }
        })];
        #[cfg(feature = "video")]
        subscriptions.push(cx.subscribe(&stage, |this, _, event: &VideoEvent, cx| {
            if matches!(event, VideoEvent::Status) && this.open {
                // The clip's first frame (or its loss) swaps the cover and the clip.
                cx.notify();
            }
        }));
        let mut view = Self {
            view: Arc::default(),
            queue: Arc::default(),
            liked: core.read(cx).liked(),
            now: None,
            duration: Duration::ZERO,
            lyrics,
            open: false,
            lyrics_on: true,
            large: None,
            is_large: false,
            video: false,
            offered: true,
            full: false,
            overlay: false,
            last_move: Instant::now(),
            hide: None,
            reveal,
            origin: Rc::new(Cell::new((0.0, 0.0))),
            position: PositionTrack::default(),
            inset_bottom: 0.0,
            glow: 0.0,
            glowed: None,
            times: (u64::MAX, SharedString::default(), SharedString::default()),
            #[cfg(feature = "video")]
            spot: stage.read(cx).spot(Surface::Stage),
            #[cfg(feature = "video")]
            stage,
            core: core.clone(),
            _subscriptions: subscriptions,
        };
        view.take_playback(&core, cx);
        view
    }

    fn take_playback(&mut self, core: &Entity<CoreModel>, cx: &mut Context<Self>) {
        let view = Arc::clone(&core.read(cx).snapshot().playback);
        if !Arc::ptr_eq(&view.queue, &self.queue) {
            self.queue = Arc::clone(&view.queue);
            let current = self.queue.current();
            self.now = current
                .map(NowTrack::of)
                .map(|now| NowTrack { has_video: now.has_video && self.offered, ..now });
            self.duration = current.map_or(Duration::ZERO, |track| track.duration());
        }
        self.view = view;
    }

    /// The clip's frames show in the cover's place: wanted, on offer, and its first frame is there. Until then (and
    /// when it fails) the cover is what shows (D-027).
    fn clip_visible(&self, cx: &gpui::App) -> bool {
        #[cfg(feature = "video")]
        {
            self.video
                && self.now.as_ref().is_some_and(|now| now.has_video)
                && matches!(self.stage.read(cx).status(), crate::video::stage::Status::Playing)
        }
        #[cfg(not(feature = "video"))]
        {
            let _ = cx;
            false
        }
    }

    /// The track's clip may take the cover's place (or not): the setting and the server's video decide.
    pub fn set_video_offered(&mut self, offered: bool, cx: &mut Context<Self>) {
        if self.offered != offered {
            self.offered = offered;
            let has_video = offered && self.queue.current().is_some_and(|track| track.has_video);
            if let Some(now) = self.now.as_mut() {
                now.has_video = has_video;
            }
            cx.notify();
        }
    }

    /// Only lyrics on screen keep their timer.
    fn sync_lyrics(&mut self, cx: &mut Context<Self>) {
        let visible = self.open && self.lyrics_on;
        self.lyrics.update(cx, |lyrics, cx| lyrics.set_visible(visible, cx));
    }

    /// The window opens or closes the stage: only open it has the tick, and the lyrics their timer.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.sync_lyrics(cx);
        cx.notify();
    }

    /// The player bar's height under the stage, or 0 with the clip alone in the window: the stage lays out in
    /// what is left above it.
    pub fn set_inset_bottom(&mut self, inset: f32, cx: &mut Context<Self>) {
        if (self.inset_bottom - inset).abs() > 0.5 {
            self.inset_bottom = inset;
            cx.notify();
        }
    }

    /// The clip on or off in the media slot.
    pub fn set_video(&mut self, video: bool, cx: &mut Context<Self>) {
        if self.video != video {
            self.video = video;
            self.sync_lyrics(cx);
            cx.notify();
        }
    }

    /// The toolbar's lyrics button: the lyrics in the right half, or the cover. The clip never gives them up.
    fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.lyrics_on = !self.lyrics_on;
        self.sync_lyrics(cx);
        cx.notify();
    }

    fn toggle_large(&mut self, cx: &mut Context<Self>) {
        self.large = Some(!self.is_large);
        cx.notify();
    }

    /// The lyrics' size in a column `width` dp wide.
    fn size_lyrics(&mut self, width: f32, cx: &mut Context<Self>) {
        let large = self.large.unwrap_or(width >= LYRICS_WIDE);
        if self.is_large != large {
            self.is_large = large;
            self.lyrics.update(cx, |lyrics, cx| lyrics.set_large(large, cx));
        }
    }

    /// The clip fills the stage or not; entering it shows the controls first.
    pub fn set_full(&mut self, full: bool, cx: &mut Context<Self>) {
        if self.full != full {
            self.full = full;
            self.hide = None;
            self.overlay = false;
            if full {
                self.show_overlay(cx);
            }
            cx.notify();
        }
    }

    /// A mouse move in the full-screen clip: the controls show and their hide deadline moves.
    fn show_overlay(&mut self, cx: &mut Context<Self>) {
        self.last_move = Instant::now();
        if self.overlay && self.hide.is_some() {
            return;
        }
        self.overlay = true;
        cx.notify();
        self.hide = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(left) =
                    this.update(cx, |this, _| OVERLAY_HIDE.saturating_sub(this.last_move.elapsed()))
                else {
                    break;
                };
                if left.is_zero() {
                    this.update(cx, |this, cx| {
                        this.overlay = false;
                        this.hide = None;
                        cx.notify();
                    })
                    .ok();
                    break;
                }
                cx.background_executor().timer(left).await;
            }
        }));
    }

    #[cfg_attr(not(feature = "video"), allow(dead_code))]
    fn times(&mut self, position: Duration) -> (SharedString, SharedString) {
        let secs = position.as_secs();
        if self.times.0 != secs {
            self.times = (secs, format::clock(position).into(), format::clock(self.duration).into());
        }
        (self.times.1.clone(), self.times.2.clone())
    }

    /// The title over the artist.
    fn titles(now: &NowTrack) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .id_type(typography::SECTION_TITLE)
                    .text_color(md::on_surface())
                    .truncate()
                    .child(now.title.clone()),
            )
            .child(
                div()
                    .id_type(typography::BODY)
                    .text_color(md::on_surface_variant())
                    .truncate()
                    .child(now.artist.clone()),
            )
    }

    /// The full-screen clip's foot block: title, artist, the thin seek line over the mono times, and the one row of controls
    /// (heart, transport, volume). Only the full-screen clip's controls use it: everywhere else the player bar has
    /// these.
    #[cfg_attr(not(feature = "video"), allow(dead_code))]
    fn block(&mut self, now: &NowTrack, layout: &Layout) -> gpui::Div {
        let view = Arc::clone(&self.view);
        let active = view.is_active();
        let duration = self.duration;
        let position = self.position.at(&view.clock, active, duration, Instant::now());
        let fraction = fraction_of(position, duration);
        let (elapsed, total) = self.times(position);
        let core = self.core.clone();
        let command = move |command: PlaybackCmd| {
            let core = core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| core.read(cx).playback(command.clone())
        };
        let queue = &view.queue;
        let transport = match view.state {
            PlaybackState::Playing => Transport::Playing,
            PlaybackState::Loading { .. } => Transport::Loading,
            _ => Transport::Stopped,
        };
        let repeat = match queue.repeat() {
            QueueRepeat::Off => Repeat::Off,
            QueueRepeat::All => Repeat::All,
            QueueRepeat::One => Repeat::One,
        };
        let liked = self.liked.contains(&now.id);
        let like_core = self.core.clone();
        let track = self.queue.current().cloned();
        let secondary = md::on_surface_variant();
        let titles = Self::titles(now);
        // A thin straight line, as in the owner's reference: the wave of the deck would fight the lyrics' calm.
        let seek = div()
            .flex()
            .flex_col()
            .gap(dp(identity::space::S1))
            .child(
                ProgressBar::new("stage-seek", fraction)
                    .bright()
                    .disabled(!active)
                    .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                    .on_change(seeker(self.core.clone(), self.position.asked(), duration)),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .id_type(typography::NUMERIC)
                    .text_color(secondary)
                    .child(elapsed)
                    .child(total),
            );
        let volume = if view.muted { 0.0 } else { view.volume };
        let (volume_core, commit_core, mute_core) = (self.core.clone(), self.core.clone(), self.core.clone());
        let volume_icon = super::player_bar::volume_icon(volume, view.muted);
        let volume_box = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .child(
                IconButton::new("stage-mute", volume_icon)
                    .tooltip(if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" }, None)
                    .on_click(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
            )
            .children((layout.volume_w > 0.0).then(|| {
                ProgressBar::slider("stage-volume", volume)
                    .neutral()
                    .width(layout.volume_w)
                    .label(|fraction| format!("{}%", (fraction * 100.0).round()))
                    .on_change(move |level, _, cx| volume_core.read(cx).playback(PlaybackCmd::Volume(level)))
                    .on_commit(move |_, _, cx| commit_core.read(cx).playback(PlaybackCmd::Save))
            }));
        let controls = div()
            .flex()
            .items_center()
            .gap(dp(identity::space::S3))
            .child(LikeButton::new("stage-like", liked).on_click(move |_, _, cx| {
                if let Some(track) = track.clone() {
                    like_core.read(cx).library(LibraryCmd::ToggleLike(track));
                }
            }))
            .child(
                PlayerControl::new("stage-transport")
                    .transport(transport)
                    .play_size(PLAY_SIDE)
                    .shuffle(queue.shuffle())
                    .repeat(repeat)
                    .disabled(queue.is_empty())
                    .on_play(command(PlaybackCmd::Toggle))
                    .on_previous(command(PlaybackCmd::Previous))
                    .on_next(command(PlaybackCmd::Next))
                    .on_shuffle(command(PlaybackCmd::ToggleShuffle))
                    .on_repeat(command(PlaybackCmd::CycleRepeat)),
            )
            .child(volume_box);
        div()
            .w(dp(layout.info_w))
            .flex()
            .flex_col()
            .child(titles)
            .child(div().pt(dp(identity::space::S4)).child(seek))
            .child(div().pt(dp(identity::space::S2)).child(controls))
    }

    /// A small floating group of round buttons on a translucent dark surface (the top bar).
    fn float(children: impl IntoIterator<Item = gpui::AnyElement>) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .p(dp(identity::space::S1))
            .rounded(dp(identity::shape::PILL))
            .bg(md::alpha(md::scheme().surface_container, 0.82))
            .children(children)
    }

    /// The top bar, the only thing written on the stage besides the lyrics (the title and the controls are the player
    /// bar's, under it): the lyrics and the clip, then *Coda*, *Impostazioni*, close.
    fn toolbar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut buttons = self.view_buttons(cx);
        buttons.push(
            IconButton::new("stage-queue", sprite::ICON_QUEUE)
                .tooltip("Coda", Some("Q"))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleQueue), cx))
                .into_any_element(),
        );
        buttons.push(
            IconButton::new("stage-settings", sprite::ICON_SETTINGS)
                .tooltip("Impostazioni", Some("Ctrl ,"))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx))
                .into_any_element(),
        );
        buttons.push(
            IconButton::new("stage-close", sprite::ICON_CLOSE)
                .tooltip("Chiudi", Some("Esc"))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StageViewEvent::Close)))
                .into_any_element(),
        );
        Self::float(buttons)
    }

    /// What the stage shows: lyrics on and off, the clip and the cover (with a clip on offer, D-027) and the lyric
    /// size (only with the lyrics showing).
    fn view_buttons(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let shown = self.lyrics_on;
        let mut buttons = vec![
            IconButton::new("stage-lyrics", sprite::ICON_LYRICS)
                .selected(shown)
                .tooltip(if shown { "Nascondi il testo" } else { "Mostra il testo" }, None)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_lyrics(cx)))
                .into_any_element(),
        ];
        // The clip in the cover's place and the way back to the cover: only with a clip on offer.
        if self.now.as_ref().is_some_and(|now| now.has_video) {
            let wanted = self.video;
            buttons.push(
                IconButton::new("stage-clip", sprite::ICON_VIDEO)
                    .selected(wanted)
                    .tooltip(if wanted { "Mostra la copertina" } else { "Mostra il videoclip" }, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let video = !this.video;
                        cx.emit(StageViewEvent::Video(video));
                    }))
                    .into_any_element(),
            );
        }
        if shown {
            buttons.push(
                IconButton::new("stage-lyric-size", if self.is_large { ICON_ZOOM_OUT } else { ICON_ZOOM_IN })
                    .tooltip(if self.is_large { "Testo più piccolo" } else { "Testo più grande" }, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_large(cx)))
                    .into_any_element(),
            );
        }
        buttons
    }

    /// The scrims over the clip's frames, which the stage leaves clear: lighter on the left, heavier behind the lyrics.
    fn clip_scrims(width: f32) -> gpui::Div {
        let scrim = |alpha: f32| -> Hsla { md::window().opacity(alpha) };
        let (from, to) = ((width * RAMP_FROM).round(), (width * RAMP_TO).round());
        let band = |x: f32, w: f32| div().absolute().top_0().left(dp(x)).w(dp(w)).h_full();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .child(band(0.0, from).bg(scrim(SCRIM_LEFT)))
            .child(band(from, to - from).child(crate::md::paint::smooth_horizontal(
                scrim(SCRIM_LEFT),
                scrim(SCRIM_RIGHT),
                10,
            )))
            .child(band(to, width.ceil() - to).bg(scrim(SCRIM_RIGHT)))
    }

    /// The cover whole, and its light on the black: on the right beside the lyrics, on both sides alone.
    fn cover(
        &mut self,
        now: &NowTrack,
        layout: &Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let strength = self.glow(window, cx);
        let (art, x) = (layout.art, layout.art_x);
        let reach = (art * SPILL_SHARE).round();
        let light = |beside: Beside, at: f32, cx: &mut Context<Self>| {
            let url = now.cover_url.as_deref()?;
            let light = spill(url, beside, strength, md::room(), cx)?;
            Some(div().absolute().top_0().left(dp(at)).w(dp(reach)).h(dp(art)).child(light))
        };
        let right = light(Beside::Right, x + art - 1.0, cx);
        let left = if self.lyrics_on { None } else { light(Beside::Left, x - reach + 1.0, cx) };
        let media = media_slot(
            Slot {
                id: "stage-media",
                width: art,
                height: art,
                cover_url: now.cover_url.clone(),
                has_video: false,
                wanted: false,
                video: false,
                covered: 0,
                on_toggle: Rc::new(|_, _, _| {}),
                radius: 0.0,
                ground: md::c(md::scheme().surface_container),
            },
            #[cfg(feature = "video")]
            None,
            window,
            cx,
        );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .bg(md::room())
            .children(right)
            .children(left)
            .child(div().absolute().top_0().left(dp(x)).child(media))
    }

    /// How strong the light beside the cover is: it follows the bass while the music plays. Still with reduced motion
    /// and in a window that is not the active one.
    fn glow(&mut self, window: &Window, cx: &mut Context<Self>) -> f32 {
        let now = Instant::now();
        let last = self.glowed.replace(now);
        if crate::motion::reduced(cx) {
            return SPILL;
        }
        if self.view.is_playing() && window.is_window_active() {
            let since = last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32());
            let bass = levels().map_or(0.0, |[low, _, _]| low);
            self.glow = eased(self.glow, bass, since);
            crate::md::anim::request_refresh(window, cx, GLOW_STEP_MS);
        }
        GLOW_REST + (SPILL - GLOW_REST) * self.glow
    }

    /// The clip fills the stage at 16:9 on black. Its controls are `full_overlay`, drawn by `Shell` after the
    /// clip's frame.
    #[cfg(feature = "video")]
    fn full_view(
        &mut self,
        (width, height): (f32, f32),
        measure: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let (w, h) = letterbox(width, height);
        let scale = window.scale_factor() * crate::theme::zoom();
        self.stage.update(cx, |stage, _| stage.set_surface_px(crate::video::size::device(w, h, scale)));
        let shape = Well { width: w, height: h, radius: 0.0, ground: md::window() };
        let well = self.stage.read(cx).well(Surface::Stage, shape, 0);
        let status = super::media::video_status(&self.stage, "stage-video-retry", cx);
        let root = div()
            .id("stage-full")
            .relative()
            .size_full()
            .bg(md::window())
            .on_mouse_move(cx.listener(|this, _, _, cx| this.show_overlay(cx)))
            // A double click on the clip leaves the full screen, as the exit button, Esc, F and V do.
            .on_click(cx.listener(|_, event: &ClickEvent, _, cx| {
                if event.click_count() >= 2 {
                    cx.emit(StageViewEvent::Full(false));
                }
            }))
            .child(measure)
            .child(div().size_full().flex().items_center().justify_center().child(well))
            .children(status.map(|line| {
                div()
                    .absolute()
                    .bottom(dp(identity::space::S6))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(line)
            }));
        root.into_any_element()
    }

    /// The full-screen clip's controls (the foot block and the exit): they show while the mouse moves and for
    /// `OVERLAY_HIDE` after. `Shell` draws them after `VideoStage`, which paints the frame over the cached
    /// stage, so they stay on top of it.
    #[cfg(feature = "video")]
    pub fn full_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !(self.full && self.open && self.reveal.get() >= 1.0) {
            return None;
        }
        // The controls fade in and out (`MOTION_FAST`) instead of popping.
        let target = if self.overlay { 1.0 } else { 0.0 };
        let shown = crate::motion::follow("stage-overlay", target, MOTION_FAST, window, cx);
        if shown <= 0.01 {
            return None;
        }
        let now = self.now.clone().filter(|now| now.has_video)?;
        let (ox, oy) = self.origin.get();
        let viewport = window.viewport_size();
        let (width, height) = (to_dp(viewport.width) - ox, to_dp(viewport.height) - oy);
        let layout = Layout::of(width, height, true);
        let entity = cx.entity().downgrade();
        let block = self.block(&now, &layout);
        // Vsync only while smoothing a seek; steady playback refreshes on the 5 Hz / 1 s clock schedule.
        if self.view.is_playing() {
            if self.position.is_smoothing() {
                crate::motion::keep_running(window, true);
            } else {
                crate::md::anim::request_refresh(
                    window,
                    cx,
                    crate::components::progress::playback_step_ms(self.position.last()),
                );
            }
        }
        let lyrics_entity = entity.clone();
        let lyrics_btn = IconButton::new("stage-full-lyrics", sprite::ICON_LYRICS)
            .tooltip("Testo e copertina", None)
            .on_click(move |_, _, cx| {
                // Turns the clip off (and keeps it off): the stage shows the cover and the lyrics.
                lyrics_entity.update(cx, |_, cx| cx.emit(StageViewEvent::Video(false))).ok();
            });
        let exit = IconButton::new("stage-full-exit", sprite::ICON_FULLSCREEN_EXIT)
            .tooltip("Esci dallo schermo intero", Some("Esc"))
            .on_click(move |_, _, cx| {
                entity.update(cx, |_, cx| cx.emit(StageViewEvent::Full(false))).ok();
            });
        let scrim = || md::window().opacity(0.72);
        Some(
            div()
                .absolute()
                .left(dp(ox))
                .top(dp(oy))
                .right_0()
                .bottom_0()
                .opacity(shown)
                .on_mouse_move(cx.listener(|this, _, _, cx| this.show_overlay(cx)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .p(dp(identity::space::S3))
                        .flex()
                        .justify_end()
                        .bg(scrim())
                        .child(Self::float([lyrics_btn.into_any_element(), exit.into_any_element()])),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .px(dp(layout.edge))
                        .py(dp(identity::space::S4))
                        .bg(scrim())
                        .child(block),
                )
                .into_any_element(),
        )
    }
}

/// The lyrics in `.cached()`: the view measures itself.
fn fill() -> StyleRefinement {
    StyleRefinement::default().size_full()
}

impl Render for StageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "video")]
        self.spot.clear();
        let viewport = window.viewport_size();
        let (vw, vh) = (to_dp(viewport.width), to_dp(viewport.height));
        let (ox, oy) = self.origin.get();
        let (width, height) = (vw - ox, (vh - oy - self.inset_bottom).max(0.0));
        let Some(now) = self.now.clone() else {
            return div().size_full().bg(md::room()).into_any_element();
        };
        #[cfg_attr(not(feature = "video"), allow(unused_variables))]
        let video = self.video && now.has_video;
        // The clip's frames show once the first is there; until then the cover is what shows (D-027).
        let clip = self.clip_visible(cx);
        let layout = Layout::of(width, height, self.lyrics_on);
        self.size_lyrics(layout.lyrics_w, cx);
        let reveal = self.reveal.get().clamp(0.0, 1.0);
        let moving = reveal < 1.0;

        let origin = Rc::clone(&self.origin);
        let measure = canvas(
            move |bounds, window, _| {
                let at = (to_dp(bounds.origin.x), to_dp(bounds.origin.y));
                let old = origin.get();
                if (old.0 - at.0).abs() > 0.5 || (old.1 - at.1).abs() > 0.5 {
                    origin.set(at);
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();

        #[cfg(feature = "video")]
        if self.full && video && !moving {
            return self.full_view((width, height), measure, window, cx);
        }

        // The clip is the backdrop (D-027) once its first frame is there and the stage has landed: `Shell` puts the
        // video stage under this view, which marks the whole stage as its place and leaves its own backdrop
        // clear so the scrims, the lyrics and the buttons go over the frames. While the stage moves the cover is
        // the backdrop.
        let backdrop_clip = clip && !moving;
        #[cfg(feature = "video")]
        if video {
            // The pipeline decodes at the 16:9 box that covers the stage (the frame is cropped to fill it), also
            // while the cover waits for the first frame.
            let scale = window.scale_factor() * crate::theme::zoom();
            let (w, h) = covering_box(width, height);
            self.stage.update(cx, |stage, _| {
                stage.set_surface_px(crate::video::size::device(w, h, scale));
            });
            if backdrop_clip {
                let bounds =
                    gpui::Bounds::new(gpui::point(dp(ox), dp(oy)), gpui::size(dp(width), dp(height)));
                self.stage.read(cx).set_backdrop(Surface::Stage, bounds);
            }
        }

        let lyrics = self.lyrics_on.then(|| {
            div()
                .absolute()
                .left(dp(layout.lyrics_x))
                .top(dp(layout.lyrics_y))
                .w(dp(layout.lyrics_w))
                .h(dp(layout.lyrics_h))
                .child(self.lyrics.clone().cached(fill()))
        });
        // The clip's frames are under this view, which stays clear for them.
        let ground =
            if backdrop_clip { Self::clip_scrims(width) } else { self.cover(&now, &layout, window, cx) };
        let content = div()
            .relative()
            .size_full()
            .opacity(if moving { reveal } else { 1.0 })
            .child(ground)
            .children(lyrics)
            .child(
                div().absolute().right(dp(layout.edge)).top(dp(identity::space::S4)).child(self.toolbar(cx)),
            );

        div().id("stage").relative().size_full().child(measure).child(content).into_any_element()
    }
}

/// `from` on its way to `to` after `since` seconds, smoothed over [`GLOW_SMOOTH_S`]. Pure.
fn eased(from: f32, to: f32, since: f32) -> f32 {
    from + (to.clamp(0.0, 1.0) - from) * (1.0 - (-since / GLOW_SMOOTH_S).exp())
}

#[cfg(test)]
mod tests {
    use psytify_design::contrast::contrast_ratio;
    use psytify_design::identity::palette::{BACKGROUND, TEXT_PRIMARY};
    use psytify_design::tokens::color::Rgba;

    use super::*;

    #[test]
    fn the_cover_is_whole_and_the_lyrics_start_past_its_light() {
        for (w, h) in [(2560.0, 1300.0), (1440.0, 760.0), (1280.0, 660.0), (960.0, 460.0)] {
            let l = Layout::of(w, h, true);
            assert!(l.art <= h && l.art <= w * ART_SHARE, "{w}: {l:?}");
            assert!(l.lyrics_x >= l.art * (1.0 + LYRICS_PAST), "{w}: {l:?}");
            assert!(l.lyrics_x + l.lyrics_w <= w - l.edge + 0.01, "{w}: {l:?}");
            assert!(l.lyrics_w > 300.0 && l.lyrics_w <= LYRICS_MAX, "{w}: {l:?}");
            assert!(l.lyrics_y + l.lyrics_h <= h + 0.01, "{w}: {l:?}");
            // The clip's control row fits its block, with the volume line or without it.
            assert!(ROW_FIXED + l.volume_w <= l.info_w + 0.01, "{w}: {l:?}");
            // Alone, the cover stands in the middle with room for its light.
            let alone = Layout::of(w, h, false);
            assert_eq!(alone.art, l.art);
            assert!((alone.art_x * 2.0 + alone.art - w).abs() <= 1.0, "{w}: {alone:?}");
        }
        assert_eq!(Layout::of(1440.0, 760.0, true).art, 760.0);
        assert!(Layout::of(1440.0, 760.0, true).lyrics_w >= LYRICS_WIDE, "the larger lyrics at 1440");
        assert!(Layout::of(1440.0, 760.0, true).volume_w >= VOLUME_LEAST, "the volume line at 1440");
    }

    #[test]
    fn the_light_follows_the_bass_without_jumping() {
        assert_eq!(eased(0.4, 1.0, 0.0), 0.4);
        let near = eased(0.0, 1.0, 0.066);
        assert!(near > 0.0 && near < 0.3, "{near}");
        assert!(eased(0.0, 1.0, 3.0) > 0.99);
        assert!(eased(0.0, 7.0, 3.0) <= 1.0);
    }

    #[cfg(feature = "video")]
    #[test]
    fn the_clip_backdrop_decodes_at_the_sixteen_by_nine_box_that_covers_the_stage() {
        // A wide stage: the width fits and the height grows to 16:9; a tall one the other way round; 16:9 as is.
        let (w, h) = covering_box(1440.0, 736.0);
        assert!((w - 1440.0).abs() < 0.01 && (h - 810.0).abs() < 0.01, "{w} x {h}");
        let (w, h) = covering_box(900.0, 900.0);
        assert!((w - 1600.0).abs() < 0.01 && (h - 900.0).abs() < 0.01, "{w} x {h}");
        assert_eq!(covering_box(1280.0, 720.0), (1280.0, 720.0));
    }

    #[cfg(feature = "video")]
    #[test]
    fn the_full_clip_is_letterboxed_in_the_box() {
        // Wider than 16:9: bars at the sides; taller: bars above and below; exact: fills.
        assert_eq!(letterbox(2000.0, 720.0), (1280.0, 720.0));
        assert_eq!(letterbox(640.0, 900.0), (640.0, 360.0));
        assert_eq!(letterbox(1280.0, 720.0), (1280.0, 720.0));
    }

    /// `window` at `alpha` over `under`.
    fn over(under: Rgba, alpha: f32) -> Rgba {
        let (u, b) = (under.bytes(), BACKGROUND.bytes());
        let mix = |i: usize| (f32::from(b[i]) * alpha + f32::from(u[i]) * (1.0 - alpha)).round() as u8;
        Rgba::rgb(mix(0), mix(1), mix(2))
    }

    #[test]
    fn the_text_keeps_aa_even_on_a_white_frame() {
        // The worst backdrop is a white frame of the clip: the scrims alone must carry the contrast.
        let white = Rgba::rgb(255, 255, 255);
        let lyrics = over(white, SCRIM_RIGHT);
        assert!(
            contrast_ratio(TEXT_PRIMARY, lyrics) >= 4.5,
            "current line: {}",
            contrast_ratio(TEXT_PRIMARY, lyrics)
        );
    }
}
