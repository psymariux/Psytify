//! The full screen (F, the sleeve in the player bar, the lyrics' «Ingrandisci»): the turntable (D-057). It takes
//! everything between the title bar and the player bar, in the world of the song.
//!
//! - The table: the sleeve of the song in a pool of light, its record out of it and turning, the needle where the song
//!   is (`components::turntable`). A press on the grooves puts the needle there, on the label it stops and starts the
//!   record, on the sleeve it goes back to the page. The pool breathes with the bass that is heard; nothing moves when
//!   the music is stopped, and with reduced motion only the needle does.
//! - Beside it the title, as large as its room allows, the artist and the album, and the synced lyrics (`LyricsView`,
//!   `Look::Stage`) with the line being sung in full ink. Without lyrics, or with the lyrics off, the title takes the
//!   column and the next song is under it.
//! - The picture is the listener's choice (`stage_face`): with *Videoclip* and a clip on offer (D-027) the sleeve grows
//!   into the clip, which takes the whole window, once its first frame is there (`full_clip`); until then, between two
//!   songs, and if it fails, the table is what shows.
//! - With *Scena 3D* the whole table stands in three dimensions (`crate::scene`): the same record, label and sleeve to
//!   press, the title as solid letters, the line being sung at its foot. Until its first picture is ready, and wherever it
//!   cannot start, the turntable is what shows.
//!
//! The transport, the seek line, the heart, the volume, the lyrics', the clip's and the queue's buttons are the player
//! bar's, which stays where it is (D-024); the way back is in the title bar.
//!
//! Entering and leaving are one gesture: `Shell` eases a reveal from 0 to 1 (or back) and shares it ([`Reveal`]). The
//! sleeve leaves its place in the bar, grows into the one on the table and lets its record out; `Shell` draws it over
//! everything while it flies ([`StageView::flying`]). Reduced motion: a cut.

use crate::components::press::Press as _;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, CursorStyle, Entity, EventEmitter, FontWeight,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Subscription, Task, Window, canvas, div, point, size,
};
use psytify_core::command::PlaybackCmd;
use psytify_core::player::Queue;
use psytify_core::player::level::levels;
use psytify_core::player::solco;
use psytify_core::snapshot::PlaybackView;
use psytify_design::identity::lacquer::{POSTER, SECTION};
use psytify_design::identity::{space, typography};
use psytify_design::tokens::motion::{MOTION_ENTER, MOTION_TRACK};
use uuid::Uuid;

#[cfg(feature = "video")]
use super::full_clip;
use super::lyrics_view::{Look as LyricLook, LyricsView};
use super::now_panel::NowTrack;
use super::player_bar::SleeveSpot;
use crate::components::icon_button::IconButton;
use crate::components::progress::{PositionTrack, fraction_of, seeker};
use crate::components::record::{Cut, disc};
use crate::components::tile::{Cover, LiveCover};
use crate::components::tooltip::TooltipBox;
use crate::components::turntable::{self, Place, Sun, Turning};
use crate::core_model::{Changed, CoreModel};
use crate::covers::Covers;
use crate::format;
use crate::md::icons::{ICON_ZOOM_IN, ICON_ZOOM_OUT};
use crate::motion::Tween;
use crate::scene::{self, Picture, Scene, Set, Touch};
use crate::theme::{DisplayText, IdText, TitleRoom, dp, fit_title, md, title_block, to_dp};
#[cfg(feature = "video")]
use crate::video::stage::{StageEvent as VideoEvent, VideoStage};
use crate::world::Look;

/// The most of the stage's width the table takes, and the air over and under it.
const TABLE_SHARE: f32 = 0.55;
const AIR: f32 = 44.0;
/// Between the table and the words.
const BESIDE: f32 = 44.0;
/// The words' column is never wider: a line longer than this is not read at a glance.
const WORDS_MAX: f32 = 860.0;
/// The lyrics take the larger size from this width.
const LYRICS_WIDE: f32 = 480.0;
/// Under this the column has no room for words: the table stands alone.
const WORDS_LEAST: f32 = 220.0;
/// The title over the lyrics, and the title alone, at most.
const TITLE_OVER: f32 = 60.0;
const TITLE_ALONE: f32 = 112.0;
/// The record's steps while it turns, and how long it takes to reach its speed or to stop.
const STEP_MS: u64 = 33;
const SPIN_MS: u32 = 700;
/// How fast the pool follows the bass: quick to open, slow to close (seconds).
const BEAT: (f32, f32) = (0.05, 0.28);
/// How often the record's grooves are looked at again.
const GROOVES_EVERY: Duration = Duration::from_secs(4);
/// The scene's sleeve and the mark on its deck, in pixels of their pictures, and the margin of the words on it.
const SCENE_COVER: f32 = 1024.0;
const SCENE_MARK: f32 = 192.0;
const SCENE_MARGIN: f32 = 40.0;
/// How long the clip's controls stay after the last mouse move.
const OVERLAY_HIDE: Duration = Duration::from_secs(3);

/// The reveal shared with `Shell`: 0 is the player bar, 1 the stage.
pub type Reveal = Rc<Cell<f32>>;

/// Where everything sits on a stage `width` x `height` dp. Pure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The sleeve: its side and its corner.
    pub side: f32,
    pub x: f32,
    pub y: f32,
    /// The words' column, as tall as the stage. No width: no room for it.
    pub words_x: f32,
    pub words_w: f32,
}

impl Layout {
    pub fn of(width: f32, height: f32) -> Self {
        let margin = if width >= 1200.0 { 56.0 } else { 32.0 };
        let tall = (height - 2.0 * AIR.min(height * 0.08)).max(120.0);
        let alone = (width - 2.0 * margin) / turntable::WIDTH;
        let beside = width * TABLE_SHARE / turntable::WIDTH;
        let room = |side: f32| width - margin - side * turntable::WIDTH - BESIDE - margin;
        let side = tall.min(beside).floor();
        let (side, words_w) = if room(side) >= WORDS_LEAST {
            (side, room(side).min(WORDS_MAX))
        } else {
            (tall.min(alone).floor(), 0.0)
        };
        // A wide stage that is not tall keeps table and words together, in its middle.
        let whole = side * turntable::WIDTH + if words_w > 0.0 { BESIDE + words_w } else { 0.0 };
        let x = ((width - whole) / 2.0).max(margin.min((width - whole).max(0.0) / 2.0)).round();
        let y = ((height - side) / 2.0).max(0.0).round();
        Self { side, x, y, words_x: x + side * turntable::WIDTH + BESIDE, words_w }
    }

    /// The table in window pixels, for a stage at `origin` (dp).
    fn place(&self, origin: (f32, f32)) -> Place {
        Place {
            sleeve: Bounds::new(
                point(dp(origin.0 + self.x), dp(origin.1 + self.y)),
                size(dp(self.side), dp(self.side)),
            ),
            out: turntable::OUT,
        }
    }
}

/// What the stage asks of the window.
pub enum StageViewEvent {
    Close,
    OpenArtist(Uuid),
    OpenAlbum(Uuid),
    /// The next song under the title: the queue.
    OpenQueue,
    /// The 3D scene could not start on this computer.
    NoScene,
}

impl EventEmitter<StageViewEvent> for StageView {}

/// The song after this one.
#[derive(Clone, PartialEq)]
struct NextUp {
    title: SharedString,
    artist: SharedString,
    cover: Option<SharedString>,
}

/// The record's motion: where its label is in its turn, and how fast it goes.
struct Spin {
    /// In steps of [`turntable::STEPS`].
    at: f32,
    speed: Tween,
    last: Option<Instant>,
}

#[cfg_attr(not(feature = "video"), allow(dead_code))]
pub struct StageView {
    core: Entity<CoreModel>,
    view: Arc<PlaybackView>,
    queue: Arc<Queue>,
    now: Option<NowTrack>,
    album: Option<Uuid>,
    next: Option<NextUp>,
    duration: Duration,
    /// The grooves of the record, the song's own, and when they were last looked at: a song heard for the first time is
    /// still being cut.
    cut: Cut,
    cut_seen: Option<(Uuid, Instant)>,
    lyrics: Entity<LyricsView>,
    /// The lyrics had words at the last draw: with words the title makes room.
    words: bool,
    open: bool,
    /// The lyrics beside the table (the player bar's lyrics button).
    lyrics_on: bool,
    /// The lyric size the person chose; `None` follows the column.
    large: Option<bool>,
    /// The lyrics are at their larger size.
    is_large: bool,
    /// The clip is what the listener wants to see, and how much of the window it has: it grows out of the sleeve (0) until it
    /// has everything (1).
    video: bool,
    clip: Tween,
    /// The line being sung is written on the clip. The lyrics' key turns it on: a clip starts clean.
    subtitles: bool,
    /// The last song whose clip has begun, and when: its label is on for a while.
    begun: Option<(Uuid, Instant)>,
    /// The 3D scene is what the listener wants, the scene itself while it is there, and how much of it is seen: it comes
    /// over the turntable when its first picture is ready, and goes before it is dropped.
    wants_scene: bool,
    scene: Option<Scene>,
    scene_seen: Tween,
    /// The song and the picture of its cover the scene has.
    scene_art: Option<(Uuid, Option<gpui::ImageId>)>,
    /// What of the scene is under the pointer, and where the pointer is on the stage.
    over: Option<(Touch, Point<Pixels>)>,
    /// The setting and the server's video allow the clip.
    offered: bool,
    /// The clip's controls are shown, until this long after the last mouse move.
    overlay: bool,
    last_move: Instant,
    hide: Option<Task<()>>,
    reveal: Reveal,
    /// Where the sleeve is in the player bar.
    from: SleeveSpot,
    /// The stage's corner in the window at the last draw, in dp, and its size.
    origin: Rc<Cell<(f32, f32)>>,
    room: Rc<Cell<(f32, f32)>>,
    position: PositionTrack,
    spin: Spin,
    label: Turning,
    /// The bass the pool follows, 0 to 1, and when it was last read.
    beat: f32,
    heard: Option<Instant>,
    /// The needle held by the listener: the share of the song under it.
    held: Option<f32>,
    #[cfg(feature = "video")]
    stage: Entity<VideoStage>,
    _subscriptions: Vec<Subscription>,
}

impl StageView {
    pub fn new(
        core: Entity<CoreModel>,
        reveal: Reveal,
        from: SleeveSpot,
        #[cfg(feature = "video")] stage: Entity<VideoStage>,
        cx: &mut Context<Self>,
    ) -> Self {
        let lyrics = cx.new(|cx| LyricsView::new(core.clone(), LyricLook::Stage, cx));
        let mut subscriptions = vec![cx.subscribe(&core, |this, core, changed: &Changed, cx| {
            if changed.playback {
                this.take_playback(&core, cx);
                if this.open {
                    cx.notify();
                }
            }
        })];
        subscriptions.push(cx.observe(&lyrics, |this, lyrics, cx| {
            // The words have come, or there are none: the title makes room, or takes it.
            if this.open && this.words != this.has_words(&lyrics, cx) {
                cx.notify();
            }
        }));
        #[cfg(feature = "video")]
        subscriptions.push(cx.subscribe(&stage, |this, _, event: &VideoEvent, cx| {
            if matches!(event, VideoEvent::Status) && this.open {
                // The clip's first frame (or its loss) swaps the table and the clip.
                cx.notify();
            }
        }));
        let mut view = Self {
            view: Arc::default(),
            queue: Arc::default(),
            now: None,
            album: None,
            next: None,
            duration: Duration::ZERO,
            cut: Cut::plain(),
            cut_seen: None,
            words: false,
            lyrics,
            open: false,
            lyrics_on: true,
            large: None,
            is_large: false,
            video: false,
            clip: Tween::at(0.0),
            subtitles: false,
            begun: None,
            wants_scene: false,
            scene: None,
            scene_seen: Tween::at(0.0),
            scene_art: None,
            over: None,
            offered: true,
            overlay: false,
            last_move: Instant::now(),
            hide: None,
            reveal,
            from,
            origin: Rc::new(Cell::new((0.0, crate::titlebar::TITLE_H))),
            room: Rc::default(),
            position: PositionTrack::default(),
            spin: Spin { at: 0.0, speed: Tween::at(0.0), last: None },
            label: Turning::default(),
            beat: 0.0,
            heard: None,
            held: None,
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
            self.album = current.and_then(|track| track.album.as_ref()).map(|album| album.id);
            self.duration = current.map_or(Duration::ZERO, |track| track.duration());
            self.next = self.queue.peek_next().map(|track| NextUp {
                title: track.title.clone().into(),
                artist: track.artist.name.clone().into(),
                cover: track.cover_url.clone().map(SharedString::from),
            });
        }
        self.view = view;
    }

    /// The clip can be seen: wanted, on offer, and its first frame is there. Until then (and when it fails) the table is
    /// what shows (D-027).
    fn clip_visible(&self, cx: &App) -> bool {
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

    /// The track's clip may take the table's place (or not): the setting and the server's video decide.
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

    /// There are lyrics to read. While they are being looked for, what there was before stays: a title that takes the
    /// whole column and gives it back a moment later would jump at every song.
    fn has_words(&self, lyrics: &Entity<LyricsView>, cx: &App) -> bool {
        let lyrics = lyrics.read(cx);
        if lyrics.is_loading() { self.words } else { lyrics.has_words() }
    }

    /// Only lyrics on screen keep their timer.
    fn sync_lyrics(&mut self, cx: &mut Context<Self>) {
        let visible = self.open && self.lyrics_on();
        self.lyrics.update(cx, |lyrics, cx| lyrics.set_visible(visible, cx));
    }

    /// The window opens or closes the stage: only open it moves, and the lyrics have their timer.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.held = None;
        self.sync_lyrics(cx);
        cx.notify();
    }

    /// The table has left the screen: the turned labels are not kept, nor the scene.
    pub fn put_away(&mut self, window: &mut Window) {
        if let Some(scene) = self.scene.take() {
            scene.close(window);
        }
        self.scene_seen = Tween::at(0.0);
        self.label.clear();
        self.label.drain(window);
        self.spin.last = None;
    }

    /// The clip is the listener's choice, or not.
    pub fn set_video(&mut self, video: bool, cx: &mut Context<Self>) {
        if self.video != video {
            self.video = video;
            self.sync_lyrics(cx);
            cx.notify();
        }
    }

    /// The clip has the whole window: nothing else is drawn under it.
    fn clip_alone(&self) -> bool {
        self.clip.value(Instant::now()) >= 1.0
    }

    /// The clip follows what is wanted: out of the sleeve once the table is there and the first frame has come, back into it
    /// when the song has none or the listener wants something else. Tells the video where to paint, and returns how much
    /// of the window it has (`Shell` draws it over everything).
    #[cfg(feature = "video")]
    pub fn follow_clip(&mut self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        let now = Instant::now();
        let up = self.open && self.reveal.get() >= 1.0 && self.clip_visible(cx);
        let ms = crate::motion::duration(MOTION_TRACK, cx);
        if self.clip.set(if up { 1.0 } else { 0.0 }, ms, now) {
            self.sync_lyrics(cx);
            let song = self.now.as_ref().map(|song| song.id);
            if up && self.begun.map(|(id, _)| id) != song {
                self.begun = song.map(|id| (id, now));
            }
        }
        let t = self.clip.value(now);
        crate::motion::keep_running(window, self.clip.running(now));
        let view = window.viewport_size();
        let place = (t > 0.0).then(|| (full_clip::grown(self.place(window).sleeve, view, t), t));
        let wanted = self.open && self.video && self.now.as_ref().is_some_and(|song| song.has_video);
        self.stage.update(cx, |stage, _| {
            if wanted {
                // Also while the first frame is on its way: the pipeline already decodes at the size it will have.
                let scale = window.scale_factor();
                let [w, h] = [view.width, view.height].map(f32::from);
                stage.set_surface_px(crate::video::size::device(w, h, scale));
            }
            stage.grow(place);
        });
        t
    }

    /// What is written on the clip: the song's label while it begins, then the line being sung. `lift`: the room the
    /// controls take at the foot.
    #[cfg(feature = "video")]
    pub fn on_clip(&mut self, lift: f32, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(song) = self.now.clone().filter(|_| self.clip_alone()) else { return Vec::new() };
        let view = window.viewport_size();
        let room = (to_dp(view.width), to_dp(view.height));
        let fresh = self.begun.is_some_and(|(id, at)| id == song.id && at.elapsed() < full_clip::LABEL_FOR);
        // The bar has the title too: with the controls up the label gives way.
        let on = if fresh && lift <= 0.0 { 1.0 } else { 0.0 };
        let shown = crate::motion::follow("clip-label", on, MOTION_ENTER, window, cx);
        let mut out = Vec::new();
        if shown > 0.0 {
            out.push(full_clip::label(&song.title, song.artist.clone(), room, shown, cx));
        } else if self.subtitles
            && let Some(verse) = self.lyrics.read(cx).verse()
        {
            out.push(full_clip::verse(verse, room, lift));
        }
        out
    }

    /// The 3D scene is the listener's choice, or not.
    pub fn set_scene(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if self.wants_scene != wanted {
            self.wants_scene = wanted;
            cx.notify();
        }
    }

    /// The scene is on its way: chosen, and its first picture not there yet.
    pub fn scene_waiting(&self) -> bool {
        self.open && self.wants_scene && scene::offered() && !self.scene.as_ref().is_some_and(Scene::ready)
    }

    /// The lyrics beside the table, or the title alone; on the clip, the line being sung at its foot.
    pub fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        let on = if self.clip_alone() { &mut self.subtitles } else { &mut self.lyrics_on };
        *on = !*on;
        self.sync_lyrics(cx);
        cx.notify();
    }

    pub fn lyrics_on(&self) -> bool {
        if self.clip_alone() { self.subtitles } else { self.lyrics_on }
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

    /// The clip's controls are up: `Shell` slides the title bar and the player bar over it.
    pub fn overlay(&self) -> bool {
        self.overlay
    }

    /// A mouse move on the clip: the controls show and their hide deadline moves.
    pub fn show_overlay(&mut self, cx: &mut Context<Self>) {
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

    /// The stage's place in the window, and its size: what the last draw measured, or a guess before the first.
    fn stage_size(&self, window: &Window) -> (f32, f32) {
        let measured = self.room.get();
        if measured.0 > 1.0 {
            return measured;
        }
        let view = window.viewport_size();
        let (_, top) = self.origin.get();
        (to_dp(view.width), (to_dp(view.height) - top - super::player_bar::BAR_H).max(0.0))
    }

    /// Where the table is now, in the window: on it, or on its way.
    fn place(&self, window: &Window) -> Place {
        let (width, height) = self.stage_size(window);
        let to = Layout::of(width, height).place(self.origin.get());
        let reveal = self.reveal.get().clamp(0.0, 1.0);
        let bar = self.from.get();
        if reveal >= 1.0 || bar.size.width <= gpui::px(1.0) {
            return to;
        }
        let from = Place { sleeve: bar, out: if self.view.is_playing() { 0.40 } else { 0.12 } };
        turntable::on_the_way(from, to, reveal)
    }

    /// The bass, smoothed: the pool opens at once and closes slowly.
    fn hear(&mut self, still: bool) -> f32 {
        let now = Instant::now();
        let since =
            self.heard.replace(now).map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32());
        let bass =
            if self.view.is_playing() && !still { levels().map_or(0.0, |[low, _, _]| low) } else { 0.0 };
        let slow = if bass > self.beat { BEAT.0 } else { BEAT.1 };
        self.beat = eased(self.beat, bass, since, slow);
        self.beat
    }

    /// What lies under everything in the window, behind the title bar and the player bar: the pool of light under the
    /// table, or the 3D scene.
    pub fn ground(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let reveal = self.reveal.get().clamp(0.0, 1.0);
        self.follow_scene(reveal, window, cx);
        if reveal <= 0.0 || self.now.is_none() || self.clip_alone() {
            return None;
        }
        let seen = self.scene_opacity(reveal);
        let mut stack = div().absolute().top_0().left_0().size_full();
        if seen < 1.0 {
            let place = self.place(window);
            let beat = self.hear(crate::motion::reduced(cx));
            let color = md::c(md::planes().pool);
            let pool = canvas(
                |_, _, _| (),
                move |_, (), window, _| turntable::paint_pool(window, &place, color, reveal, beat),
            );
            stack = stack.child(pool.absolute().size_full());
        }
        if seen > 0.0
            && let Some(scene) = self.scene.as_mut()
        {
            stack = stack.child(scene.paint(seen, window));
        }
        Some(stack.into_any_element())
    }

    /// How much of the scene is seen: it goes at once when the table starts back to the bar. Exactly 1 when it is all there:
    /// the turntable is then not drawn, and cannot be pressed.
    fn scene_opacity(&self, reveal: f32) -> f32 {
        let open = if reveal >= 1.0 { 1.0 } else { ((reveal - 0.8) / 0.2).clamp(0.0, 1.0) };
        self.scene_seen.value(Instant::now()) * open
    }

    /// Starts the scene when it is wanted, tells it where the song is, and lets it go when it is not.
    fn follow_scene(&mut self, reveal: f32, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.open && self.wants_scene && scene::offered();
        let now = Instant::now();
        let Some(song) = self.now.clone().filter(|_| wanted) else {
            let ms = crate::motion::duration(MOTION_ENTER, cx);
            self.scene_seen.set(0.0, ms, now);
            crate::motion::keep_running(window, self.scene_seen.running(now));
            if self.open
                && !self.scene_seen.running(now)
                && let Some(scene) = self.scene.take()
            {
                scene.close(window);
            }
            return;
        };
        if self.scene.is_none() {
            self.scene = Scene::open(cx);
        }
        let (width, height) = self.stage_size(window);
        let origin = self.origin.get();
        let position = self.position.at(&self.view.clock, self.view.is_active(), self.duration, now);
        let progress = fraction_of(position, self.duration);
        let still = crate::motion::reduced(cx);
        let set = self.set_of(&song, cx);
        let Some(scene) = self.scene.as_mut() else { return };
        if let Some(set) = set {
            scene.give(set);
        }
        let scale = window.scale_factor();
        let px = |v: f32| f32::from(dp(v)) * scale;
        let view = window.viewport_size();
        let view = Scene::view(
            (f32::from(view.width) * scale, f32::from(view.height) * scale),
            [px(origin.0), px(origin.1), px(width), px(height)],
        );
        let table = scene::Table { view, paint: paint(), progress, letters: scene::Board::default() };
        if !scene.follow(table, self.view.is_playing(), still) {
            // It could not start: the turntable stays, and the choice is not offered again.
            self.scene = None;
            cx.emit(StageViewEvent::NoScene);
            return;
        }
        let ms = crate::motion::duration(MOTION_TRACK, cx);
        self.scene_seen.set(if scene.ready() && reveal >= 1.0 { 1.0 } else { 0.0 }, ms, now);
        crate::motion::keep_running(window, self.scene_seen.running(now));
    }

    /// The song's things for the scene, when it does not have them as they are now.
    fn set_of(&mut self, song: &NowTrack, cx: &mut Context<Self>) -> Option<Set> {
        self.look_at_grooves(song.id);
        let grooves = self.cut.bytes();
        let art = song.cover_url.as_ref().and_then(|url| {
            // The largest there is, and until it comes the small one.
            Covers::tier(url, SCENE_COVER, cx)
                .or_else(|| Some(Covers::art(url, cx)?.for_device_px(SCENE_COVER)))
        });
        if song.cover_url.is_some()
            && art.is_none()
            && self.scene.as_ref().is_some_and(|scene| !scene.ready())
        {
            // A blank sleeve would be the first thing seen.
            return None;
        }
        let key = art.as_ref().map(|art| art.id);
        let scene = self.scene.as_ref()?;
        if self.scene_art == Some((song.id, key)) && scene.has(|set| set.grooves == grooves) {
            return None;
        }
        self.scene_art = Some((song.id, key));
        let cover = art.as_deref().and_then(Picture::of);
        let mark = crate::md::brand::mark_picture(SCENE_MARK, cx).as_deref().and_then(Picture::of);
        let plain = || Picture::plain(crate::world::lit().planes.mark);
        Some(Set {
            song: song.id,
            title: song.title.as_ref().into(),
            cover: Arc::new(cover.unwrap_or_else(plain)),
            grooves,
            mark: Arc::new(mark.unwrap_or_else(plain)),
        })
    }

    /// The scene as something to press: the same record, label and sleeve as on the turntable.
    fn touch(&mut self, now: &NowTrack, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (width, height) = self.stage_size(window);
        let origin = self.origin.get();
        let scale = window.scale_factor();
        let size = window.viewport_size();
        let px = |v: f32| f32::from(dp(v)) * scale;
        let whole = (f32::from(size.width) * scale, f32::from(size.height) * scale);
        let view = Scene::view(whole, [px(origin.0), px(origin.1), px(width), px(height)]);
        let shrink = view.size.0 as f32 / whole.0.max(1.0) * scale;
        let at = move |p: Point<Pixels>| view.touch(f32::from(p.x) * shrink, f32::from(p.y) * shrink);
        let planes = md::planes();
        let verse = self.lyrics_on.then(|| self.lyrics.read(cx).verse()).flatten();
        let flat = !scene::writes(&now.title);
        let mut area = div()
            .id("stage-scene")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let corner = point(dp(origin.0), dp(origin.1));
                let over = at(event.position).map(|touch| (touch, event.position - corner));
                let same =
                    |a: Option<(Touch, _)>, b: Option<(Touch, _)>| a.map(|(on, _)| on) == b.map(|(on, _)| on);
                if !same(this.over, over) {
                    this.over = over;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside && this.over.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| match at(event.position) {
                    Some(Touch::Label) => this.core.read(cx).playback(PlaybackCmd::Toggle),
                    Some(Touch::Groove(to)) if this.view.is_active() => {
                        seeker(this.core.clone(), this.position.asked(), this.duration)(to, window, cx);
                    }
                    Some(Touch::Sleeve) => cx.emit(StageViewEvent::Close),
                    _ => {}
                }),
            );
        if self.over.is_some() {
            area = area.cursor_pointer();
        }
        // The moment under the pointer, as on the line of the bar.
        if let Some((Touch::Groove(to), at)) = self.over
            && self.view.is_active()
        {
            let time = TooltipBox::new(format::clock(self.duration.mul_f32(to)));
            area = area.child(div().absolute().left(at.x + dp(14.0)).top(at.y - dp(40.0)).child(time));
        }
        if flat {
            // Letters the display face does not have are printed beside the sleeve, not built.
            let room = TitleRoom { width: width * 0.5, height: height * 0.3, lines: 3, least: 30.0 };
            let (lines, size) = fit_title(&now.title, POSTER.at(84.0), room, cx);
            let title = title_block(lines, size, room.width, md::c(planes.text), cx);
            area = area.child(div().absolute().top(dp(height * 0.04)).left(dp(width * 0.37)).child(title));
        }
        if let Some(verse) = verse {
            let line =
                div().display(SECTION.at((height * 0.036).clamp(20.0, 34.0))).text_color(md::c(planes.text));
            area = area.child(
                div()
                    .absolute()
                    .bottom(dp(18.0))
                    .left(dp(SCENE_MARGIN))
                    .max_w(dp((width - 2.0 * SCENE_MARGIN).min(980.0)))
                    .child(line.child(verse)),
            );
        }
        area.into_any_element()
    }

    /// The song's grooves on the record, looked at again every few seconds.
    fn look_at_grooves(&mut self, id: Uuid) {
        let fresh = |(seen, at): (Uuid, Instant)| seen == id && at.elapsed() < GROOVES_EVERY;
        if !self.cut_seen.is_some_and(fresh) {
            self.cut_seen = Some((id, Instant::now()));
            self.cut = Cut::song(solco::of(id).as_deref());
        }
    }

    /// The step of the label's turn, and whether the record still moves.
    fn turn(&mut self, still: bool) -> (u16, bool) {
        let now = Instant::now();
        let playing = self.view.is_playing() && !still && self.held.is_none();
        self.spin.speed.set(if playing { 1.0 } else { 0.0 }, if still { 0 } else { SPIN_MS }, now);
        let speed = self.spin.speed.value(now);
        let since = self
            .spin
            .last
            .replace(now)
            .map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32().min(0.2));
        let steps = f32::from(turntable::STEPS);
        self.spin.at = (self.spin.at + since * speed * 1000.0 / STEP_MS as f32) % steps;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let step = self.spin.at as u16;
        (step, playing || self.spin.speed.running(now))
    }

    /// The table: shadows, record, sleeve and arm, for a box whose corner is at `origin` in the window.
    fn table(
        &mut self,
        now: &NowTrack,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let place = self.place(window);
        let flying = self.reveal.get() < 1.0;
        let still = crate::motion::reduced(cx);
        let look: &'static Look = crate::world::lit();
        let scale = window.scale_factor();
        let (step, moving) = self.turn(still);
        if moving && !flying {
            crate::md::anim::request_refresh(window, cx, STEP_MS);
        }

        // Where the song is: the needle, and the light.
        let position =
            self.position.at(&self.view.clock, self.view.is_active(), self.duration, Instant::now());
        let t = self.held.unwrap_or_else(|| fraction_of(position, self.duration));
        let on = crate::motion::follow("stage-arm", if flying { 0.0 } else { 1.0 }, MOTION_TRACK, window, cx);
        let up = !self.view.is_playing() || self.held.is_some() || on < 1.0;
        let lift = crate::motion::follow("stage-lift", if up { 1.0 } else { 0.0 }, MOTION_ENTER, window, cx);
        let angle = turntable::arm_angle(t, on);
        let sun = Sun { t, high: self.reveal.get().clamp(0.0, 1.0) };

        let radius_px = place.radius() * scale;
        self.look_at_grooves(now.id);
        let record = disc(&self.cut, radius_px * 2.0, cx);
        let across = radius_px * 2.0 * psytify_design::identity::lacquer::LABEL;
        let label = now.cover_url.as_ref().and_then(|url| {
            let art = Covers::art(url, cx)?;
            // On its way the label is drawn as it is: turning it at every size would make a picture a frame.
            if flying {
                Some(art.for_device_px(across))
            } else {
                let art = art.for_device_px(across);
                Some(self.label.step(Some(url), &art, across, step))
            }
        });
        self.label.drain(window);

        let local = |at: Bounds<Pixels>| Bounds::new(at.origin - origin, at.size);
        let sleeve_at = local(place.sleeve);
        let table = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                turntable::paint_table(window, &place, record.as_ref(), label.as_ref(), look, sun);
            },
        )
        .absolute()
        .size_full();
        let side = to_dp(place.sleeve.size.width);
        let sleeve = div()
            .id("stage-sleeve")
            .absolute()
            .left(sleeve_at.origin.x)
            .top(sleeve_at.origin.y)
            .size(place.sleeve.size.width)
            .cursor_pointer()
            .on_press(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StageViewEvent::Close)))
            .child(
                LiveCover::new("stage-cover", side, now.cover_url.clone())
                    .radius(psytify_design::identity::lacquer::SLEEVE),
            );
        let arm = canvas(
            |_, _, _| (),
            move |_, (), window, _| turntable::paint_arm(window, &place, angle, lift, look, sun),
        )
        .absolute()
        .size_full();
        let mut stack = div().absolute().top_0().left_0().size_full().child(table);
        if !flying {
            stack = stack.child(self.needle(place, local(place.record()), cx));
        }
        stack = stack.child(sleeve);
        if !flying {
            stack = stack.child(arm);
        }
        // The moment under a needle held by hand.
        if let Some(held) = self.held {
            let time = format::clock(self.duration.mul_f32(held));
            let at = local(place.record());
            stack = stack.child(
                div()
                    .absolute()
                    .left(at.origin.x + at.size.width / 2.0)
                    .top(at.origin.y - dp(38.0))
                    .child(TooltipBox::new(time)),
            );
        }
        stack
    }

    /// The record as something to touch: the grooves take the needle, the label stops and starts the music.
    fn needle(&self, place: Place, at: Bounds<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity().downgrade();
        let holding = self.held.is_some();
        let seek = seeker(self.core.clone(), self.position.asked(), self.duration);
        let active = self.view.is_active();
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if !holding {
                    return;
                }
                // Window-wide listeners only while the needle is held.
                let moved = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                    let to = place.held_at(event.position);
                    moved
                        .update(cx, |this, cx| {
                            this.held = Some(to);
                            cx.notify();
                        })
                        .ok();
                });
                let released = entity.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, _, window, cx| {
                    let to = place.held_at(event.position);
                    released
                        .update(cx, |this, cx| {
                            this.held = None;
                            cx.notify();
                        })
                        .ok();
                    seek(to, window, cx);
                });
            },
        )
        .absolute()
        .size_0();
        div()
            .id("stage-record")
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y)
            .size(at.size.width)
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if place.on_label(event.position) {
                        this.core.read(cx).playback(PlaybackCmd::Toggle);
                    } else if active && let Some(to) = place.groove_at(event.position) {
                        this.held = Some(to);
                        cx.notify();
                    }
                }),
            )
            .child(follow)
            .into_any_element()
    }

    /// The table on its way from the bar, or back to it: `Shell` draws it over everything.
    pub fn flying(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let reveal = self.reveal.get();
        if reveal <= 0.0 || reveal >= 1.0 {
            return None;
        }
        let now = self.now.clone()?;
        Some(self.table(&now, Point::default(), window, cx).into_any_element())
    }

    /// The words beside the table: the title and who plays it, then the lyrics, or the next song.
    fn words(&mut self, now: &NowTrack, width: f32, height: f32, cx: &mut Context<Self>) -> gpui::Div {
        let planes = md::planes();
        let (ink, soft) = (md::c(planes.text), md::c(planes.soft));
        let reading = self.lyrics_on && self.words;
        let (role, room) = if reading {
            (POSTER.at(TITLE_OVER), TitleRoom { width, height: height * 0.24, lines: 2, least: 26.0 })
        } else {
            (POSTER.at(TITLE_ALONE), TitleRoom { width, height: height * 0.46, lines: 4, least: 34.0 })
        };
        let (lines, size) = fit_title(&now.title, role, room, cx);
        let title = title_block(lines, size, width, ink, cx);
        let artist = now.artist_id;
        let credit = |id: &'static str, text: SharedString| {
            div()
                .id(id)
                .min_w_0()
                .truncate()
                .cursor_pointer()
                .hover(move |style| style.underline().text_color(ink))
                .child(text)
        };
        let mut credits = div().flex().items_baseline().gap(dp(12.0)).child(
            credit("stage-artist", now.artist.clone())
                .flex_none()
                .max_w(dp(width * 0.7))
                .display(SECTION)
                .text_color(ink)
                .on_press(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(StageViewEvent::OpenArtist(artist));
                })),
        );
        if let (Some(album), Some(id)) = (now.album.clone(), self.album) {
            credits = credits.child(
                credit("stage-album", album)
                    // The two faces do not share the box their baseline is taken from.
                    .relative()
                    .top(dp(-2.0))
                    .id_type(typography::BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(soft)
                    .on_press(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(StageViewEvent::OpenAlbum(id));
                    })),
            );
        }
        let head = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(dp(if reading { 10.0 } else { 18.0 }))
            .child(div().id("stage-title").when_album(self.album, cx).child(title))
            .child(credits);
        let mut column = div().w(dp(width)).h(dp(height)).flex().flex_col();
        if reading {
            let zoom =
                IconButton::new("stage-lyric-size", if self.is_large { ICON_ZOOM_OUT } else { ICON_ZOOM_IN })
                    .size(36.0)
                    .tooltip(if self.is_large { "Testo più piccolo" } else { "Testo più grande" }, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_large(cx)));
            column = column
                .pt(dp((height * 0.055).max(16.0)))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(dp(space::S3))
                        .child(div().flex_1().min_w_0().child(head))
                        .child(div().flex_none().child(zoom)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .mt(dp((height * 0.04).max(14.0)))
                        .child(self.lyrics.clone().cached(fill())),
                );
            return column;
        }
        // The lyrics keep looking for their words also while nothing is written.
        column = column.justify_center().gap(dp((height * 0.06).clamp(20.0, 44.0))).child(head);
        if let Some(next) = self.next.clone() {
            column = column.child(Self::next_up(next, width, cx));
        }
        column
    }

    /// The next song, small under the title: a press opens the queue.
    fn next_up(next: NextUp, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let planes = md::planes();
        let (ink, soft) = (md::c(planes.text), md::c(planes.soft));
        let line = |text: SharedString, color| {
            div().id_type(typography::SECONDARY_BODY).text_color(color).truncate().child(text)
        };
        div()
            .id("stage-next")
            .flex_none()
            .max_w(dp(width.min(420.0)))
            .flex()
            .items_center()
            .gap(dp(14.0))
            .cursor_pointer()
            .on_press(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StageViewEvent::OpenQueue)))
            .child(Cover::new(52.0).url(next.cover).radius(psytify_design::identity::lacquer::SLEEVE))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(line("Poi".into(), soft))
                    .child(line(next.title, ink).font_weight(FontWeight::SEMIBOLD))
                    .child(line(next.artist, soft)),
            )
            .into_any_element()
    }
}

/// The title opens its album, when it has one.
trait AlbumLink: Sized {
    fn when_album(self, album: Option<Uuid>, cx: &mut Context<StageView>) -> Self;
}

impl AlbumLink for gpui::Stateful<gpui::Div> {
    fn when_album(self, album: Option<Uuid>, cx: &mut Context<StageView>) -> Self {
        let Some(album) = album else { return self };
        self.cursor_pointer().on_press(cx.listener(move |_, _: &ClickEvent, _, cx| {
            cx.emit(StageViewEvent::OpenAlbum(album));
        }))
    }
}

/// The lyrics in `.cached()`: the view measures itself.
fn fill() -> StyleRefinement {
    StyleRefinement::default().size_full()
}

impl Render for StageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (origin, room) = (Rc::clone(&self.origin), Rc::clone(&self.room));
        let measure = canvas(
            move |bounds, window, _| {
                let at = (to_dp(bounds.origin.x), to_dp(bounds.origin.y));
                let big = (to_dp(bounds.size.width), to_dp(bounds.size.height));
                let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() > 0.5 || (a.1 - b.1).abs() > 0.5;
                if far(origin.get(), at) || far(room.get(), big) {
                    origin.set(at);
                    room.set(big);
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let Some(now) = self.now.clone() else {
            return div().size_full().child(measure).into_any_element();
        };
        self.words = self.has_words(&self.lyrics.clone(), cx);
        let (width, height) = self.stage_size(window);
        let reveal = self.reveal.get().clamp(0.0, 1.0);
        let moving = reveal < 1.0;
        let layout = Layout::of(width, height);
        self.size_lyrics(layout.words_w, cx);
        let (ox, oy) = self.origin.get();
        // The turntable and its words give way to the scene as it comes.
        let aside = 1.0 - self.scene_opacity(reveal);
        let scene = (!moving && aside < 1.0 && self.wants_scene).then(|| self.touch(&now, window, cx));
        let picture = if moving || aside <= 0.0 {
            // `Shell` draws it, over the bar it comes from.
            None
        } else {
            Some(self.table(&now, point(dp(ox), dp(oy)), window, cx).opacity(aside).into_any_element())
        };
        let words = (layout.words_w > 0.0 && aside > 0.0).then(|| {
            // They come in as the sleeve lands.
            let shown = ((reveal - 0.45) / 0.55).clamp(0.0, 1.0);
            self.words(&now, layout.words_w, height, cx)
                .absolute()
                .top_0()
                .left(dp(layout.words_x + 26.0 * (1.0 - shown)))
                .opacity(shown * aside)
        });
        div()
            .id("stage")
            .relative()
            .size_full()
            .child(measure)
            .children(words)
            .children(picture)
            .children(scene)
            .into_any_element()
    }
}

/// The colours of the scene: the world of the song in full light, and round it the room of the night.
fn paint() -> scene::Paint {
    let lit = &crate::world::lit().planes;
    scene::Paint {
        ground: scene::light(lit.room),
        shade: scene::light(lit.shadow),
        accent: scene::light(lit.mark),
        letters: scene::light(lit.slab),
        room: (!crate::world::is_day()).then(|| scene::light(md::planes().room)),
    }
}

/// `from` on its way to `to` after `since` seconds, smoothed over `slow` seconds. Pure.
fn eased(from: f32, to: f32, since: f32, slow: f32) -> f32 {
    from + (to.clamp(0.0, 1.0) - from) * (1.0 - (-since / slow).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_and_the_words_share_the_stage() {
        for (w, h) in [(2560.0, 1276.0), (1920.0, 914.0), (1440.0, 734.0), (1280.0, 660.0), (960.0, 434.0)] {
            let l = Layout::of(w, h);
            assert!(l.side + 2.0 * l.y <= h + 1.0, "{w}: {l:?}");
            assert!(l.x >= 24.0 && l.words_x + l.words_w <= w - 24.0, "{w}: {l:?}");
            assert!(l.words_x >= l.x + l.side * turntable::WIDTH, "{w}: {l:?}");
            assert!(l.words_w >= WORDS_LEAST && l.words_w <= WORDS_MAX, "{w}: {l:?}");
        }
        assert!(Layout::of(1440.0, 734.0).side > 400.0, "the sleeve is large at 1440");
    }

    #[test]
    fn a_narrow_stage_keeps_the_table_alone() {
        let l = Layout::of(520.0, 434.0);
        assert!(l.words_w == 0.0 && l.side * turntable::WIDTH <= 520.0, "{l:?}");
        // Its middle.
        assert!((l.x * 2.0 + l.side * turntable::WIDTH - 520.0).abs() <= 2.0, "{l:?}");
    }

    #[test]
    fn the_pool_follows_the_bass_without_jumping() {
        assert_eq!(eased(0.4, 1.0, 0.0, BEAT.0), 0.4);
        let near = eased(0.0, 1.0, 0.033, BEAT.0);
        assert!(near > 0.2 && near < 0.8, "{near}");
        assert!(eased(1.0, 0.0, 0.033, BEAT.1) > 0.8, "it closes slowly");
        assert!(eased(0.0, 7.0, 3.0, BEAT.0) <= 1.0);
    }
}
