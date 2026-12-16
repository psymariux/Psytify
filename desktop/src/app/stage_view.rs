//! The stage (F, and the lyrics card's «Ingrandisci»): the full-screen player, laid out after the owner's
//! reference (D-023). It takes everything under the title bar.
//!
//! - Backdrop: the playing cover fills the window, darkened so the text reads. With a music video on offer (D-027)
//!   the video takes the cover's place there: once its first frame is there it plays full-bleed (cropped to
//!   fill) behind everything, under the same scrims, and the lyrics, the titles and the buttons stay on top;
//!   until then, and if it fails or is switched off, the cover is the backdrop. On the left it stays sharp
//!   enough to recognise; towards the right half, where the lyrics are, it melts into the core's pre-blurred
//!   copy of the same cover (GPUI has no per-element blur: the sharp and the blurred image are crossfaded in
//!   vertical strips). Both are drawn grey with a faint wash of the blurred colour on top, then the `window`
//!   scrims: lighter on the left, heavier behind the lyrics and along the foot. No glow, no shadow (D-019).
//! - Right half: the synced lyrics (`LyricsView`, `Look::Stage`) at 26 / 34, the current line `text-primary`
//!   at the upper middle, the past ones dimmed, the coming ones fainter and softer the further they are. With
//!   the lyrics off the same place shows the cover large.
//! - Foot, left: the title and the artist. The transport, the seek line, the heart and the volume are the player
//!   bar's, which stays on screen under the stage (D-024), so they are not repeated here; the full-screen clip
//!   (no bar) keeps its own copy of them in its auto-hiding controls.
//! - Top left: a small floating bar of round buttons: *Coda* (Q), the clip full screen (V, when the track has
//!   one), the window's full screen (F11), *Impostazioni* (Ctrl+,), close (Esc).
//! - Foot, right: lyrics on and off, the clip and the cover (with a clip on offer), and the lyric size.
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
    ParentElement, Render, SharedString, StyleRefinement, Styled, StyledImage, Subscription, Task, Window,
    canvas, div,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{PlaybackState, Queue, Repeat as QueueRepeat};
use psytify_core::snapshot::PlaybackView;
use psytify_design::identity::{self, typography};
use psytify_design::sprite;
#[cfg(feature = "video")]
use psytify_design::tokens::motion::MOTION_FAST;
use psytify_design::tokens::size::cover::ART_STAGE_MAX;
use uuid::Uuid;

use super::lyrics_view::{Look, LyricsView};
#[cfg(feature = "video")]
use super::media::slot_height;
use super::media::{Slot, media_slot};
use super::now_panel::NowTrack;
use crate::actions::{OpenSettings, ToggleFullscreen, ToggleQueue};
use crate::components::icon_button::IconButton;
use crate::components::like_button::LikeButton;
use crate::components::player_control::{PlayerControl, Repeat, Transport};
use crate::components::progress::{PositionTrack, ProgressBar, fraction_of, seeker};
use crate::core_model::{Changed, CoreModel};
use crate::covers::Covers;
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
/// The lyrics start at this share of the width (or after the foot block, if that is further right).
const LYRICS_SHARE: f32 = 0.46;
/// The lyric column is never wider than this.
const LYRICS_MAX: f32 = 760.0;
/// Room kept under the lyrics for the round buttons at the foot.
const FOOT_BUTTONS: f32 = identity::space::CONTROL + identity::space::S4;
/// The foot row without the volume line: heart, transport (four 32 dp glyph buttons, the pill, their gaps),
/// the volume glyph and the row's gaps.
const ROW_FIXED: f32 = 32.0 + (4.0 * 32.0 + PLAY_SIDE * 1.4 + 4.0 * 12.0) + 32.0 + 4.0 + 2.0 * 12.0;
/// The volume line, at most; under `VOLUME_LEAST` it is left out (the glyph still mutes).
const VOLUME_MAX: f32 = 96.0;
const VOLUME_LEAST: f32 = 48.0;
/// How long the full-screen clip's controls stay after the last mouse move.
const OVERLAY_HIDE: Duration = Duration::from_secs(3);

/// The backdrop's darkening (`window` at these opacities). Left: the cover still reads. Right: behind the
/// lyrics, so the current line keeps AA even on a white cover. Foot: behind the title, artist, times and
/// transport (`text-secondary` keeps AA on a white cover).
const SCRIM_LEFT: f32 = 0.45;
const SCRIM_RIGHT: f32 = 0.78;
const SCRIM_FOOT: f32 = 0.85;
/// The horizontal scrim and the blur ramp go from left to right between these shares of the width.
const RAMP_FROM: f32 = 0.30;
const RAMP_TO: f32 = 0.60;
/// Strips of the sharp-to-blurred crossfade.
const BLUR_STRIPS: usize = 24;
/// The blurred cover's colour over the grey layers.
const COLOUR_WASH: f32 = 0.35;
/// The foot scrim rises this far above the foot block.
const FOOT_RAMP: f32 = 160.0;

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
    /// The lyric column (or the large cover) in the stage.
    pub lyrics_x: f32,
    pub lyrics_y: f32,
    pub lyrics_w: f32,
    pub lyrics_h: f32,
    /// The large cover (a square) in the lyric column's place, centred in it (the lyrics off).
    pub media_w: f32,
    pub media_h: f32,
    pub media_x: f32,
    pub media_y: f32,
}

impl Layout {
    pub fn of(width: f32, height: f32) -> Self {
        let edge = if width >= 1200.0 { identity::space::S6 } else { identity::space::S5 };
        let info_w = (width * INFO_SHARE).clamp(INFO_MIN, INFO_MAX).min((width - 2.0 * edge).max(0.0));
        let spare = info_w - ROW_FIXED;
        let volume_w = if spare >= VOLUME_LEAST { spare.min(VOLUME_MAX) } else { 0.0 };
        let lyrics_x = (width * LYRICS_SHARE).max(edge + info_w + identity::space::S6).round();
        let lyrics_w = (width - lyrics_x - edge).clamp(0.0, LYRICS_MAX);
        let lyrics_y = edge;
        let lyrics_h = (height - lyrics_y - edge - FOOT_BUTTONS).max(0.0);
        let side = lyrics_w.min(lyrics_h).min(ART_STAGE_MAX);
        let media_x = lyrics_x + ((lyrics_w - side) / 2.0).max(0.0);
        let media_y = lyrics_y + ((lyrics_h - side) / 2.0).max(0.0);
        Self {
            edge,
            info_w,
            volume_w,
            lyrics_x,
            lyrics_y,
            lyrics_w,
            lyrics_h,
            media_w: side,
            media_h: side,
            media_x,
            media_y,
        }
    }
}

/// The opacity of the blurred cover in strip `index` of the ramp's `BLUR_STRIPS` (index `BLUR_STRIPS`, past
/// `RAMP_TO`, is whole).
/// Pure.
fn strip_alpha(index: usize) -> f32 {
    // Smoothstep, so the crossfade has no visible start or end.
    let t = ((index as f32 + 0.5) / BLUR_STRIPS as f32).min(1.0);
    if index >= BLUR_STRIPS { 1.0 } else { t * t * (3.0 - 2.0 * t) }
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
    /// The lyrics in the right half (the foot's lyrics button); off, the cover takes their place.
    lyrics_on: bool,
    /// The larger lyric size (the foot's zoom button).
    large: bool,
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
    /// The cover's colour and blurred backdrop.
    tinted: crate::md::tint::Tinted,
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
            large: false,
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
            tinted: crate::md::tint::Tinted::new(),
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
            let url = self.now.as_ref().and_then(|now| now.cover_url.clone());
            let core = core.clone();
            self.tinted.follow(url.as_deref(), &core, |stage: &mut Self| &mut stage.tinted, cx);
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

    /// The foot's lyrics button: the lyrics in the right half, or the cover. The clip never gives them up.
    fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.lyrics_on = !self.lyrics_on;
        self.sync_lyrics(cx);
        cx.notify();
    }

    fn toggle_large(&mut self, cx: &mut Context<Self>) {
        self.large = !self.large;
        let large = self.large;
        self.lyrics.update(cx, |lyrics, cx| lyrics.set_large(large, cx));
        cx.notify();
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

    /// A small floating group of round buttons on a translucent dark surface (the top bar, the foot's pair).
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

    /// The top bar: *Coda*, the clip full screen (with a clip), the window's full screen, *Impostazioni*,
    /// close. Each is a real command of the window (an action, with its shortcut) or of the stage.
    fn toolbar(&self, now: &NowTrack, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let fullscreen = window.is_fullscreen();
        let entity = cx.entity().downgrade();
        let mut buttons = vec![
            IconButton::new("stage-queue", sprite::ICON_QUEUE)
                .tooltip("Coda", Some("Q"))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleQueue), cx))
                .into_any_element(),
        ];
        if now.has_video {
            buttons.push(
                IconButton::new("stage-full", sprite::ICON_VIDEO)
                    .tooltip("Video a schermo intero", Some("V"))
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |_, cx| cx.emit(StageViewEvent::Full(true))).ok();
                    })
                    .into_any_element(),
            );
        }
        buttons.push(
            IconButton::new(
                "stage-window-full",
                if fullscreen { sprite::ICON_FULLSCREEN_EXIT } else { sprite::ICON_FULLSCREEN },
            )
            .tooltip(if fullscreen { "Esci dallo schermo intero" } else { "Schermo intero" }, Some("F11"))
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleFullscreen), cx))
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

    /// The foot's buttons: lyrics on and off, the clip and the cover (with a clip on offer, D-027) and the lyric
    /// size (only with the lyrics showing).
    fn foot_buttons(&self, cx: &mut Context<Self>) -> gpui::Div {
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
                IconButton::new("stage-lyric-size", if self.large { ICON_ZOOM_OUT } else { ICON_ZOOM_IN })
                    .tooltip(if self.large { "Testo più piccolo" } else { "Testo più grande" }, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_large(cx)))
                    .into_any_element(),
            );
        }
        Self::float(buttons)
    }

    /// The cover filling the stage, darkened (see the module docs). The sharp cover is a square anchored on
    /// the left, as tall as the stage (or as wide as the ramp's end, if that is more), so the whole artwork
    /// reads in the left half; the blurred one fills the stage. Edges are on whole dp, so no strip overlaps
    /// another (an overlap shows as a darker seam).
    fn backdrop(
        &mut self,
        now: &NowTrack,
        width: f32,
        height: f32,
        clip: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let floor = md::window();
        let _ = self.tinted.tint(window);
        let (from, to) = ((width * RAMP_FROM).round(), (width * RAMP_TO).round());
        let side = height.max(to).ceil();
        let device = side * window.scale_factor();
        let sharp = now.cover_url.as_deref().filter(|_| !clip).and_then(|url| {
            Covers::tier(url, device, cx)
                .or_else(|| Covers::art(url, cx).map(|art| art.for_device_px(device)))
        });
        let blurred = self.tinted.backdrop().filter(|_| !clip);
        let mut layers = div().absolute().top_0().left_0().size_full().overflow_hidden();
        // With the clip the layer stays clear: the frames are under it and the scrims darken them as they do the cover.
        if !clip {
            layers = layers.bg(floor);
        }
        if let Some(sharp) = sharp {
            layers = layers.child(
                gpui::img(sharp)
                    .absolute()
                    .left_0()
                    .top(dp(((height - side) / 2.0).round()))
                    .size(dp(side))
                    .grayscale(true),
            );
        }
        if let Some(blurred) = blurred.clone() {
            // The sharp cover melts into the blurred one between `RAMP_FROM` and `RAMP_TO`, then stays blurred:
            // each strip shows its slice of one full-stage image.
            let edges: Vec<f32> = (0..=BLUR_STRIPS)
                .map(|index| (from + (to - from) * index as f32 / BLUR_STRIPS as f32).round())
                .chain([width.ceil()])
                .collect();
            for (index, pair) in edges.windows(2).enumerate() {
                let (x, w) = (pair[0], pair[1] - pair[0]);
                if w <= 0.0 {
                    continue;
                }
                layers = layers.child(
                    div().absolute().top_0().left(dp(x)).w(dp(w)).h_full().overflow_hidden().child(
                        gpui::img(blurred.clone())
                            .absolute()
                            .top_0()
                            .left(dp(-x))
                            .w(dp(width))
                            .h(dp(height))
                            .object_fit(gpui::ObjectFit::Cover)
                            .grayscale(true)
                            .opacity(strip_alpha(index)),
                    ),
                );
            }
            layers = layers.child(
                gpui::img(blurred)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover)
                    .opacity(COLOUR_WASH),
            );
        }
        let scrim = |alpha: f32| -> Hsla { floor.opacity(alpha) };
        let band = |x: f32, w: f32| div().absolute().top_0().left(dp(x)).w(dp(w)).h_full();
        layers
            .child(band(0.0, from).bg(scrim(SCRIM_LEFT)))
            .child(band(from, to - from).child(crate::md::paint::smooth_horizontal(
                scrim(SCRIM_LEFT),
                scrim(SCRIM_RIGHT),
                10,
            )))
            .child(band(to, width.ceil() - to).bg(scrim(SCRIM_RIGHT)))
    }

    /// The foot scrim: solid behind the foot block, easing out `FOOT_RAMP` above it.
    fn foot_scrim(block_h: f32) -> gpui::Div {
        let floor = md::window();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(dp(block_h + FOOT_RAMP))
            .flex()
            .flex_col()
            .child(div().h(dp(FOOT_RAMP)).w_full().child(crate::md::paint::smooth_vertical(
                floor.opacity(0.0),
                floor.opacity(SCRIM_FOOT),
                8,
            )))
            .child(div().flex_1().w_full().bg(floor.opacity(SCRIM_FOOT)))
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
        let layout = Layout::of(width, height);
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
            return div().size_full().bg(md::window()).into_any_element();
        };
        #[cfg_attr(not(feature = "video"), allow(unused_variables))]
        let video = self.video && now.has_video;
        // The clip's frames show once the first is there; until then the cover is what shows (D-027).
        let clip = self.clip_visible(cx);
        let layout = Layout::of(width, height);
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

        let right: gpui::AnyElement = if self.lyrics_on {
            div()
                .absolute()
                .left(dp(layout.lyrics_x))
                .top(dp(layout.lyrics_y))
                .w(dp(layout.lyrics_w))
                .h(dp(layout.lyrics_h))
                .child(self.lyrics.clone().cached(fill()))
                .into_any_element()
        } else {
            // The cover large: the clip is the backdrop, the cover stays a cover.
            let media = media_slot(
                Slot {
                    id: "stage-media",
                    width: layout.media_w,
                    height: layout.media_h,
                    cover_url: now.cover_url.clone(),
                    has_video: false,
                    wanted: false,
                    video: false,
                    covered: 0,
                    on_toggle: Rc::new(|_, _, _| {}),
                    radius: identity::shape::HERO,
                    ground: md::c(md::scheme().surface_container),
                },
                #[cfg(feature = "video")]
                None,
                window,
                cx,
            );
            div().absolute().left(dp(layout.media_x)).top(dp(layout.media_y)).child(media).into_any_element()
        };

        let backdrop = self.backdrop(&now, width, height, backdrop_clip, window, cx);
        // The foot: the title and the artist; the controls are the player bar's, under the stage (D-024).
        let titles = Self::titles(&now).w(dp(layout.info_w));
        let block_h = 44.0;
        let content = div()
            .relative()
            .size_full()
            .opacity(if moving { reveal } else { 1.0 })
            .child(backdrop)
            .child(Self::foot_scrim(block_h + layout.edge))
            .child(right)
            // In reading order, for Tab: the top bar, the titles, the foot's pair.
            .child(
                div()
                    .absolute()
                    .left(dp(layout.edge))
                    .top(dp(layout.edge))
                    .child(self.toolbar(&now, window, cx)),
            )
            .child(div().absolute().left(dp(layout.edge)).bottom(dp(layout.edge)).child(titles))
            .child(
                div().absolute().right(dp(layout.edge)).bottom(dp(layout.edge)).child(self.foot_buttons(cx)),
            );

        div().id("stage").relative().size_full().child(measure).child(content).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use psytify_design::contrast::contrast_ratio;
    use psytify_design::identity::palette::{BACKGROUND, TEXT_PRIMARY, TEXT_SECONDARY};
    use psytify_design::tokens::color::Rgba;

    use super::*;

    #[test]
    fn the_lyrics_take_the_right_half_and_the_foot_block_the_left() {
        for (w, h) in [(2560.0, 1399.0), (1440.0, 860.0), (1280.0, 759.0), (960.0, 560.0)] {
            let l = Layout::of(w, h);
            // The lyric column starts past the foot block and stays inside the window.
            assert!(l.lyrics_x >= l.edge + l.info_w + identity::space::S6 - 0.5, "{w}: {l:?}");
            assert!(l.lyrics_x + l.lyrics_w <= w - l.edge + 0.01, "{w}: {l:?}");
            assert!(l.lyrics_w > 240.0 && l.lyrics_w <= LYRICS_MAX, "{w}: {l:?}");
            assert!(l.lyrics_y + l.lyrics_h + FOOT_BUTTONS + l.edge <= h + 0.01, "{w}: {l:?}");
            // The foot row fits its block, with the volume line or without it.
            assert!(ROW_FIXED + l.volume_w <= l.info_w + 0.01, "{w}: {l:?}");
            // The large cover sits inside the lyric column.
            assert_eq!(l.media_w, l.media_h);
            assert!(l.media_x >= l.lyrics_x && l.media_x + l.media_w <= l.lyrics_x + l.lyrics_w + 0.01);
            assert!(l.media_w <= ART_STAGE_MAX);
        }
        assert!(Layout::of(1440.0, 860.0).volume_w >= VOLUME_LEAST, "the volume line at 1440");
        assert_eq!(Layout::of(1440.0, 860.0).lyrics_x, (1440.0 * LYRICS_SHARE).round());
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

    #[test]
    fn the_blur_ramps_up_and_ends_whole() {
        assert!(strip_alpha(0) > 0.0);
        for index in 1..=BLUR_STRIPS {
            assert!(strip_alpha(index) >= strip_alpha(index - 1));
        }
        assert_eq!(strip_alpha(BLUR_STRIPS), 1.0);
    }

    /// `window` at `alpha` over `under`.
    fn over(under: Rgba, alpha: f32) -> Rgba {
        let (u, b) = (under.bytes(), BACKGROUND.bytes());
        let mix = |i: usize| (f32::from(b[i]) * alpha + f32::from(u[i]) * (1.0 - alpha)).round() as u8;
        Rgba::rgb(mix(0), mix(1), mix(2))
    }

    #[test]
    fn the_text_keeps_aa_even_on_a_white_cover() {
        // The worst backdrop is a white cover: the scrims alone must carry the contrast.
        let white = Rgba::rgb(255, 255, 255);
        let lyrics = over(white, SCRIM_RIGHT);
        assert!(
            contrast_ratio(TEXT_PRIMARY, lyrics) >= 4.5,
            "current line: {}",
            contrast_ratio(TEXT_PRIMARY, lyrics)
        );
        // The foot block sits on the left scrim and the foot scrim together.
        let foot = over(over(white, SCRIM_LEFT), SCRIM_FOOT);
        assert!(
            contrast_ratio(TEXT_SECONDARY, foot) >= 4.5,
            "artist: {}",
            contrast_ratio(TEXT_SECONDARY, foot)
        );
        assert!(contrast_ratio(TEXT_PRIMARY, foot) >= 7.0);
    }
}
