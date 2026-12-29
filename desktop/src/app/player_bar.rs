//! The player bar (D-024, D-057): the one persistent control of the desktop player, a slab of lacquer at the foot of
//! the window, under the sidebar, the page and the right panel. It is always there: with the Now deck open, with the
//! queue or the lyrics, in full screen. The shell gives it a row of its own (`BAR_H` dp), so nothing slides over it and
//! no panel covers or moves it. Its action colour is that of the song's world, whatever page is open.
//!
//! Three zones on one row, the centre truly centred:
//! - left: the sleeve of the song with its record, out while it plays (a click opens the full screen), the title over
//!   the artist (a click opens the *In riproduzione* deck), the heart;
//! - centre: the transport (shuffle, previous, the play key, next, repeat) over the song's own shape, with the times at
//!   its ends and the knob on it;
//! - right: jam and clip (when there are any), Connect, lyrics, queue, the volume (a glyph by level, which mutes, and its
//!   line) and the full screen.
//!
//! The controls give way as the window narrows (`plan`): the volume line, the jam and clip buttons, shuffle and
//! repeat, the mono times; the heart moves to the right zone when the left one is too short. Every command goes
//! to the core.
//!
//! When the track changes the record goes in, the cover changes and the record comes out again, while the title and the
//! artist rise; reduced motion cuts it.
//!
//! The position is not in the snapshot: `PositionTrack` draws it from the core's clock at every frame, eased when
//! the core re-anchors, held on a seek's target until the core answers. While the track plays and the bar shows,
//! each draw asks for the next frame (`keep_running`), so the line and the times move with the audio,
//! not in 250 ms steps; paused, stopped or hidden there is no frame.

use crate::components::press::Press as _;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, canvas, div,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{Clock, PlaybackState, Repeat as QueueRepeat};
use psytify_core::snapshot::{ConnectView, JamPhase, JamView, PlaybackView};
use psytify_design::identity;
use psytify_design::identity::lacquer::{GAP, SLEEVE};
use psytify_design::sprite;
use psytify_design::tokens::motion::ease_out;
use uuid::Uuid;

use super::track_menu::TrackMenu;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::with_secondary_click;
use crate::components::heart::Heart;
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::progress::{PositionTrack, ProgressBar, fraction_of, seeker};
use crate::components::record::LiveSleeve;
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons;
use crate::md::lacquer::Lacquer as _;
use crate::motion::keep_running;
use crate::theme::md;
use crate::theme::{IdText, dp};
use crate::world::Look;

/// What the bar asks of the window.
pub enum BarEvent {
    ToggleQueue,
    /// The lyrics button: the side panel on *Testo*.
    ToggleLyrics,
    /// The Connect button: the side panel on *Connect*.
    ToggleConnect,
    /// The title: the side panel on *In riproduzione*.
    ToggleNow,
    /// The cover and F: the full screen.
    ToggleFocus,
    /// The playing track's artist name: opens the artist page.
    OpenArtist(uuid::Uuid),
    /// The jam mark: opens the Jam page.
    OpenJam,
    /// Right click on the playing track info: opens its track menu.
    Menu(Box<TrackMenu>),
    /// «Videoclip»: the clip in place of the sleeve, `video` feature only.
    #[cfg(feature = "video")]
    ToggleVideo,
    /// «Videoclip» with Shift: the clip fills the window, this time only.
    #[cfg(feature = "video")]
    FullVideo,
}

/// The jam sign in the bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum JamChip {
    /// No jam: nothing.
    #[default]
    None,
    Connecting,
    /// In a room: the code and how many people (for the hint).
    Live {
        tip: SharedString,
    },
}

/// The jam sign from its view. Pure.
pub fn jam_chip(view: &JamView) -> JamChip {
    match view.phase {
        JamPhase::Idle => JamChip::None,
        JamPhase::Connecting => JamChip::Connecting,
        JamPhase::Open => {
            let people = match view.members.len() {
                1 => "1 persona".to_owned(),
                n => format!("{n} persone"),
            };
            let code = view.code.as_deref().unwrap_or("…");
            JamChip::Live { tip: format!("Jam {code} · {people}").into() }
        }
    }
}

/// The volume glyph for a level (`volume_off`, `volume_down`, `volume_up`): muted or silent, low, loud. Pure.
pub fn volume_icon(volume: f32, muted: bool) -> &'static str {
    if muted || volume <= 0.0 {
        sprite::ICON_MUTE
    } else if volume < 0.5 {
        sprite::ICON_VOLUME_LOW
    } else {
        sprite::ICON_VOLUME
    }
}

/// What the bar shows at a width: controls drop in the reverse of the order in `plan` as it narrows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// The centre column's width: the transport and the seek line.
    pub centre_w: f32,
    pub slider: bool,
    pub extras: bool,
    pub connect: bool,
    pub lyrics: bool,
    pub queue: bool,
    pub shuffle_repeat: bool,
    /// The mono times at the ends of the seek line.
    pub times: bool,
    /// The heart beside the title; else it is the first button of the right zone.
    pub heart_left: bool,
}

/// A small button and its gap.
const BUTTON_W: f32 = SMALL_BUTTON + 2.0;
/// The volume group's room: its line and the gap before it.
const VOLUME_ROOM: f32 = VOLUME_LINE + 12.0;
/// The left zone's least: the cover, its gap and a title that still reads.
const LEFT_LEAST: f32 = SLEEVE_ROOM + 14.0 + 72.0;
/// The centre column's range, and its share of the window.
const CENTRE_MIN: f32 = 220.0;
const CENTRE_MAX: f32 = 760.0;
const CENTRE_SHARE: f32 = 0.42;
/// The centre column holds shuffle and repeat from this width, the mono times from the second.
const CENTRE_SHUFFLE: f32 = 340.0;
const CENTRE_TIMES: f32 = 260.0;

/// Which controls fit in a bar `width` dp wide. Pure. `extras` counts the jam and clip buttons that exist.
pub fn plan(width: f32, extras: usize) -> Plan {
    // In a narrow window the centre gives way before the title of the song does.
    let beside = width - 2.0 * (PAD + LEFT_LEAST);
    let centre_w = (width * CENTRE_SHARE).min(beside).clamp(CENTRE_MIN, CENTRE_MAX);
    // The sides share what is left of the centre column equally, so the centre stays on the window's middle.
    let side = ((width - centre_w) / 2.0 - PAD).max(0.0);
    let heart_left = side >= LEFT_LEAST + BUTTON_W;
    // The stage and the volume glyph are always there (the heart too, wherever it sits).
    let mut left = side - 2.0 * BUTTON_W - 8.0 - if heart_left { 0.0 } else { BUTTON_W };
    let mut take = |cost: f32| {
        if left >= cost {
            left -= cost;
            true
        } else {
            left = -1.0;
            false
        }
    };
    let queue = take(BUTTON_W);
    let lyrics = take(BUTTON_W);
    let connect = take(BUTTON_W);
    let slider = take(VOLUME_ROOM);
    let extras_fit = extras == 0 || take(extras as f32 * BUTTON_W);
    Plan {
        centre_w,
        slider,
        extras: extras_fit,
        connect,
        lyrics,
        queue,
        shuffle_repeat: centre_w >= CENTRE_SHUFFLE,
        times: centre_w >= CENTRE_TIMES,
        heart_left,
    }
}

impl EventEmitter<BarEvent> for PlayerBar {}

impl PlayerBar {
    /// «Videoclip». It keeps its place from track to track, dimmed when there is no clip, so that the buttons beside
    /// it never jump.
    #[cfg(feature = "video")]
    fn video_button(&self, cx: &mut Context<Self>) -> Option<IconButton> {
        let now = self.now.as_ref()?;
        let offered = now.track.has_video && self.video_offered;
        Some(
            IconButton::new("video-toggle", sprite::ICON_VIDEO)
                .size(SMALL_BUTTON)
                .glyph_size(GLYPH)
                .look(crate::world::look_of(self.world.unwrap_or_else(crate::world::house_ix)))
                .selected(offered && self.video_shown)
                .on_style(OnStyle::Active)
                .disabled(!offered)
                .tooltip(
                    if offered { "Videoclip · Maiusc: schermo intero" } else { "Videoclip non disponibile" },
                    Some("V"),
                )
                .on_click(cx.listener(|_, event: &ClickEvent, _, cx| {
                    cx.emit(if event.modifiers().shift {
                        BarEvent::FullVideo
                    } else {
                        BarEvent::ToggleVideo
                    });
                })),
        )
    }

    #[cfg(not(feature = "video"))]
    fn video_button(&self, _: &mut Context<Self>) -> Option<IconButton> {
        None
    }
}

/// The playing track, with the texts already ready.
struct Now {
    track: Track,
    title: SharedString,
    artist: SharedString,
    total: SharedString,
    cover_url: Option<SharedString>,
    duration: Duration,
}

impl Now {
    fn of(track: &Track) -> Self {
        Self {
            track: track.clone(),
            title: track.title.clone().into(),
            artist: track.artist.name.clone().into(),
            total: format::clock_ms(track.duration_ms).into(),
            cover_url: track.cover_url.clone().map(SharedString::from),
            duration: track.duration(),
        }
    }
}

pub struct PlayerBar {
    core: Entity<CoreModel>,
    view: Arc<PlaybackView>,
    connect: Arc<ConnectView>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<Now>,
    /// What is open (its button is lit).
    lit: Lit,
    /// The stage is open (its button is lit).
    stage: bool,
    /// The full-screen clip covers the window: the bar is not drawn, so it asks for no frame.
    hidden: bool,
    /// The clip is on screen somewhere (the «Videoclip» button is lit).
    #[cfg(feature = "video")]
    video_shown: bool,
    /// The clip may take the cover's place: the setting is on and the video is a suitable one (D-027).
    #[cfg(feature = "video")]
    video_offered: bool,
    /// When the track last changed: its texts rise in.
    swap: Option<Instant>,
    /// The position drawn at each frame.
    position: PositionTrack,
    /// The elapsed time text, rebuilt only when the second changes.
    elapsed: (u64, SharedString),
    /// The jam sign.
    jam: JamChip,
    /// The bar's width in dp (measured at each draw): which controls fit.
    width: f32,
    /// The world of the song that plays, kept until the next one's cover is seen.
    world: Option<usize>,
    /// Where the sleeve was last painted: the full screen's comes out of it.
    sleeve: SleeveSpot,
    /// It is on the turntable now.
    sleeve_away: bool,
    _changes: Subscription,
}

/// The place of the sleeve while it is on the turntable: a press calls it back.
fn empty_place(look: &'static Look) -> impl IntoElement {
    let side = LiveSleeve::width(COVER);
    div().w(dp(side)).h(dp(COVER)).child(
        div()
            .size(dp(COVER))
            .rounded(dp(SLEEVE))
            .bg(md::c(look.planes.chosen))
            .flex()
            .items_center()
            .justify_center()
            .child(icons::Icon::new(icons::KEYBOARD_ARROW_DOWN, md::c(look.planes.mark)).size(26.0)),
    )
}

/// Which of the bar's panel buttons are lit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lit {
    pub lyrics: bool,
    pub queue: bool,
    pub connect: bool,
}

/// Where the bar's sleeve is in the window.
pub type SleeveSpot = std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>;

impl PlayerBar {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let snapshot = core.read(cx).snapshot();
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.core_changed(&core, *changed, cx));
        let mut bar = Self {
            now: None,
            view: Arc::clone(&snapshot.playback),
            connect: Arc::clone(&snapshot.connect),
            liked: core.read(cx).liked(),
            core,
            lit: Lit::default(),
            stage: false,
            hidden: false,
            #[cfg(feature = "video")]
            video_shown: false,
            #[cfg(feature = "video")]
            video_offered: true,
            swap: None,
            position: PositionTrack::default(),
            elapsed: (u64::MAX, SharedString::default()),
            jam: JamChip::None,
            width: crate::app::BAR_ASSUMED_W,
            world: None,
            sleeve: SleeveSpot::default(),
            sleeve_away: false,
            _changes: changes,
        };
        bar.jam = jam_chip(&bar.core.read(cx).jam_view());
        bar.rebuild_now(false);
        bar
    }

    /// Where the sleeve is, for the full screen.
    pub fn sleeve_spot(&self) -> SleeveSpot {
        std::rc::Rc::clone(&self.sleeve)
    }

    /// The song's world: its cover's, or the house when it has none.
    fn look(&mut self, cx: &mut App) -> &'static Look {
        let seen = match self.now.as_ref().and_then(|now| now.cover_url.as_ref()) {
            Some(url) => crate::covers::Covers::world(url, cx),
            None => Some(crate::world::house_ix()),
        };
        self.world = seen.or(self.world);
        crate::world::look_of(self.world.unwrap_or_else(crate::world::house_ix))
    }

    /// The bar's width, measured at the draw: the controls that do not fit give way.
    fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if (self.width - width).abs() > 0.5 {
            self.width = width;
            cx.notify();
        }
    }

    /// The buttons lit for what is open.
    pub fn set_lit(&mut self, lit: Lit, cx: &mut Context<Self>) {
        if self.lit != lit {
            self.lit = lit;
            cx.notify();
        }
    }

    /// The sleeve is on the turntable, or on its way: its place here is empty.
    pub fn set_sleeve_away(&mut self, away: bool, cx: &mut Context<Self>) {
        if self.sleeve_away != away {
            self.sleeve_away = away;
            cx.notify();
        }
    }

    /// The stage is open or not (its button lights up).
    pub fn set_stage(&mut self, stage: bool, cx: &mut Context<Self>) {
        if self.stage != stage {
            self.stage = stage;
            cx.notify();
        }
    }

    /// The track's clip is on offer (the setting «Videoclip al posto della copertina» and a suitable video): without
    /// it the «Videoclip» button is not there.
    #[cfg(feature = "video")]
    pub fn set_video_offered(&mut self, offered: bool, cx: &mut Context<Self>) {
        if self.video_offered != offered {
            self.video_offered = offered;
            cx.notify();
        }
    }

    /// The clip is on screen (or not): lights «Videoclip».
    #[cfg(feature = "video")]
    pub fn set_video_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.video_shown != shown {
            self.video_shown = shown;
            cx.notify();
        }
    }

    /// The full-screen clip covers the bar (or uncovers it): covered, it has no frames.
    pub fn set_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.hidden != hidden {
            self.hidden = hidden;
            cx.notify();
        }
    }

    fn core_changed(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let mut dirty = false;
        if changed.playback {
            let snapshot = core.read(cx).snapshot();
            let same_queue = Arc::ptr_eq(&snapshot.playback.queue, &self.view.queue);
            self.view = Arc::clone(&snapshot.playback);
            if !same_queue {
                let animate = !crate::motion::reduced(cx);
                self.rebuild_now(animate);
            }
            dirty = true;
        }
        if changed.connect {
            self.connect = core.read(cx).connect_view();
            let animate = !crate::motion::reduced(cx);
            self.rebuild_now(animate);
            dirty = true;
        }
        if changed.library {
            let liked = core.read(cx).liked();
            if !Arc::ptr_eq(&self.liked, &liked) {
                self.liked = liked;
                dirty = true;
            }
        }
        if changed.jam {
            let chip = jam_chip(&core.read(cx).jam_view());
            if chip != self.jam {
                self.jam = chip;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    /// The playing track's texts; a different track makes them rise in.
    fn rebuild_now(&mut self, animate: bool) {
        let next = self
            .connect
            .target
            .as_ref()
            .and_then(|target| target.track.as_ref())
            .or_else(|| self.view.queue.current())
            .map(Now::of);
        let old = self.now.as_ref().map(|now| now.track.id);
        if animate && old.is_some() && old != next.as_ref().map(|now| now.track.id) {
            self.swap = Some(Instant::now());
        }
        self.now = next;
    }

    /// Progress of the track-change move (0..=1), or `None` at rest.
    fn swap_progress(&mut self, now: Instant) -> Option<f32> {
        let start = self.swap.as_ref()?;
        let ms = psytify_design::tokens::motion::MOTION_TRACK.ms as f32;
        let t = now.saturating_duration_since(*start).as_secs_f32() * 1000.0 / ms;
        if t >= 1.0 {
            self.swap = None;
            return None;
        }
        Some(ease_out(t.max(0.0)))
    }

    fn elapsed_label(&mut self, position: Duration) -> SharedString {
        let secs = position.as_secs();
        if self.elapsed.0 != secs {
            self.elapsed = (secs, format::clock(position).into());
        }
        self.elapsed.1.clone()
    }
}

impl Render for PlayerBar {
    /// The slab, and the three zones on it. Lit toggles are in the action colour with a dot; the heart fills.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let swap = self.swap_progress(now);
        let look = self.look(cx);
        let Look { scheme, planes } = look;
        let (ink, soft) = (md::c(planes.text), md::c(planes.soft));
        let view = Arc::clone(&self.view);
        let connect = Arc::clone(&self.connect);
        let remote = connect.target.as_ref();
        let active = remote.map_or_else(|| view.is_active(), |t| t.track.is_some());
        let clock: &Clock = remote.map_or(&view.clock, |t| &t.clock);
        let is_running = remote.map_or_else(|| view.is_playing(), |t| t.playing);
        let duration = self.now.as_ref().map_or(Duration::ZERO, |now| now.duration);
        let position = self.position.at(clock, active, duration, now);
        let fraction = fraction_of(position, duration);
        // Frames at vsync only while a transition or seek smoothing runs; steady playback refreshes
        // on the shared 5 Hz / 1 s clock schedule (`request_refresh`).
        let animate = swap.is_some() || (is_running && !self.hidden && self.position.is_smoothing());
        keep_running(window, animate);
        let groove = self.now.as_ref().and_then(|now| psytify_core::player::solco::of(now.track.id));
        // The groove grows while it is carved, and the bar under the playhead moves with the sound.
        let still = crate::motion::reduced(cx);
        let carving = groove.as_ref().is_some_and(|groove| groove.is_moving());
        if !animate && !self.hidden && (is_running || carving) {
            let step = crate::components::progress::playback_step_ms(position);
            crate::md::anim::request_refresh(window, cx, if still { step } else { step.min(LIVE_STEP_MS) });
        }
        let elapsed = self.elapsed_label(position);
        let total = self.now.as_ref().map_or_else(|| SharedString::from("0:00"), |now| now.total.clone());

        let queue = &view.queue;
        let playing = remote.map_or_else(
            || matches!(view.state, PlaybackState::Playing | PlaybackState::Loading { .. }),
            |t| t.playing || t.loading,
        );
        let shuffle_on = remote.map_or_else(|| queue.shuffle(), |t| t.shuffle);
        let repeat_mode = remote.map_or_else(|| queue.repeat(), |t| t.repeat);
        let (repeat_icon, repeat_on) = match repeat_mode {
            QueueRepeat::Off => (sprite::ICON_REPEAT, false),
            QueueRepeat::All => (sprite::ICON_REPEAT, true),
            QueueRepeat::One => (sprite::ICON_REPEAT_ONE, true),
        };
        let muted = remote.map_or(view.muted, |t| t.muted);
        let volume = if muted { 0.0 } else { remote.map_or(view.volume, |t| t.volume) };
        let empty = remote.map_or_else(|| queue.is_empty(), |t| t.track.is_none() && t.queue_len == 0);
        let core = self.core.clone();
        let command = move |command: PlaybackCmd| {
            let core = core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| core.read(cx).playback(command.clone())
        };

        // The bar reads its own width at each draw and redraws once if the plan changes.
        let probe = {
            let bar = cx.entity().downgrade();
            let known = self.width;
            canvas(
                move |bounds, _, cx| {
                    let width = crate::theme::to_dp(bounds.size.width);
                    if (width - known).abs() > 0.5 {
                        cx.defer(move |cx| {
                            bar.update(cx, |bar, cx| bar.set_width(width, cx)).ok();
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };
        let video = self.video_button(cx);
        let extras = usize::from(self.jam != JamChip::None) + usize::from(video.is_some());
        let plan = plan(self.width, extras);
        let small = SMALL_BUTTON;

        let glyph = |id: &'static str, icon: &'static str| {
            IconButton::new(id, icon).size(small).glyph_size(GLYPH).look(look)
        };

        // The play key is the one filled control; previous and next are solid glyphs beside it.
        let transport = div()
            .flex_none()
            .h(dp(TRANSPORT_H))
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .when(plan.shuffle_repeat, |row| {
                row.child(
                    glyph("bar-shuffle", sprite::ICON_SHUFFLE)
                        .selected(shuffle_on)
                        .tooltip("Casuale", Some("Ctrl+S"))
                        .disabled(empty)
                        .on_click(command(PlaybackCmd::ToggleShuffle)),
                )
            })
            .child(
                glyph("bar-prev", sprite::ICON_PREVIOUS)
                    .size(TRANSPORT_BUTTON)
                    .glyph_size(STEP_GLYPH)
                    .bright()
                    .tooltip("Precedente", Some("Ctrl+←"))
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Previous)),
            )
            .child(
                div().mx(dp(8.0)).child(
                    glyph("bar-play", if playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY })
                        .primary()
                        .size(PLAY_KEY)
                        .glyph_size(PLAY_GLYPH)
                        .tooltip(if playing { "Pausa" } else { "Riproduci" }, Some("Spazio"))
                        .disabled(empty)
                        .on_click(command(PlaybackCmd::Toggle)),
                ),
            )
            .child(
                glyph("bar-next", sprite::ICON_NEXT)
                    .size(TRANSPORT_BUTTON)
                    .glyph_size(STEP_GLYPH)
                    .bright()
                    .tooltip("Successivo", Some("Ctrl+→"))
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Next)),
            )
            .when(plan.shuffle_repeat, |row| {
                row.child(
                    glyph("bar-repeat", repeat_icon)
                        .selected(repeat_on)
                        .tooltip(
                            match repeat_mode {
                                QueueRepeat::Off => "Ripeti",
                                QueueRepeat::All => "Ripeti: tutta la coda",
                                QueueRepeat::One => "Ripeti: questo brano",
                            },
                            Some("Ctrl+R"),
                        )
                        .disabled(empty)
                        .on_click(command(PlaybackCmd::CycleRepeat)),
                )
            });

        // The seek line: the song's own shape between its two times (D-055). The release asks the core to
        // seek and tells the position it asked for, so the line stays there until the core answers.
        let time = |text: SharedString, end: bool| {
            let cell = div()
                .flex_none()
                .w(dp(TIME_W))
                .flex()
                .id_type(identity::typography::NUMERIC)
                .text_color(soft);
            if end { cell.justify_start().child(text) } else { cell.justify_end().child(text) }
        };
        let seek = div()
            .flex_none()
            .h(dp(SEEK_ROW_H))
            .w_full()
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .when(plan.times, |row| row.child(time(elapsed.clone(), false).text_color(ink)))
            .child(
                div().flex_1().min_w_0().child(
                    ProgressBar::new("bar-seek", fraction)
                        .solco(groove, is_running)
                        .look(look)
                        .disabled(!active)
                        .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                        .on_change(seeker(self.core.clone(), self.position.asked(), duration)),
                ),
            )
            .when(plan.times, |row| row.child(time(total.clone(), true)));
        let centre = div()
            .flex_none()
            .w(dp(plan.centre_w))
            .flex()
            .flex_col()
            .items_center()
            // The key stands away from the slab's edge, the line close to the other.
            .relative()
            .top(dp(3.0))
            .child(transport)
            .child(seek);

        // The track: the sleeve, the title over the artist, then the heart.
        let rise = swap.map_or(0.0, |t| (1.0 - t) * TEXT_RISE);
        let fade = swap.unwrap_or(1.0);
        let heart = self.now.as_ref().map(|now| {
            let liked = self.liked.contains(&now.track.id);
            let track = now.track.clone();
            let core = self.core.clone();
            let button = glyph("bar-like", sprite::ICON_HEART)
                .icon_on(sprite::ICON_HEART_FILL)
                .selected(liked)
                .on_style(OnStyle::Active)
                .bright()
                .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
                .on_click(move |_, _, cx| core.read(cx).library(LibraryCmd::ToggleLike(track.clone())));
            Heart::new(("bar-heart", now.track.id.as_u64_pair().0), liked, button)
                .color(md::c(look.planes.mark))
        });
        let (heart_left, heart_right) = if plan.heart_left { (heart, None) } else { (None, heart) };
        let mut track = div().flex_1().min_w_0().h_full().flex().items_center().gap(dp(identity::space::S2));
        match &self.now {
            Some(now) => {
                let spot = std::rc::Rc::clone(&self.sleeve);
                let away = self.sleeve_away;
                let sleeve = if away {
                    empty_place(look).into_any_element()
                } else {
                    LiveSleeve::new("bar-cover-art", COVER, now.cover_url.clone(), is_running)
                        .look(look)
                        .into_any_element()
                };
                let cover = with_tooltip(
                    div()
                        .id("bar-cover")
                        .relative()
                        .flex_none()
                        .cursor_pointer()
                        .on_press(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleFocus)))
                        .child(sleeve)
                        .child(
                            canvas(move |bounds, _, _| spot.set(bounds), |_, (), _, _| {})
                                .absolute()
                                .top_0()
                                .left_0()
                                .size(dp(COVER)),
                        ),
                    if away { "Riduci" } else { "Schermo intero" },
                    Some("F".into()),
                );
                // The next cover is asked for now, so a track change never waits for it.
                if let Some(url) = view.queue.upcoming().next().and_then(|(_, track)| track.cover_url.clone())
                {
                    let _ = crate::covers::Covers::art(&url, cx);
                }
                let second: gpui::AnyElement = match &view.state {
                    // A failure is a shape and a sentence, never a red paragraph.
                    PlaybackState::Error(message) if remote.is_none() => div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(dp(6.0))
                        .child(div().flex_none().size(dp(8.0)).rounded_full().bg(md::c(scheme.error)))
                        .child(
                            div()
                                .min_w_0()
                                .id_type(identity::typography::SECONDARY_BODY)
                                .text_color(ink)
                                .truncate()
                                .child(SharedString::from(message.clone())),
                        )
                        .into_any_element(),
                    _ => {
                        let artist = now.track.artist.id;
                        div()
                            .id("bar-artist")
                            .min_w_0()
                            .id_type(identity::typography::SECONDARY_BODY)
                            .text_size(dp(14.0))
                            .text_color(soft)
                            .truncate()
                            .cursor_pointer()
                            .hover(move |style| style.underline().text_color(ink))
                            .on_press(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(BarEvent::OpenArtist(artist));
                            }))
                            .child(now.artist.clone())
                            .into_any_element()
                    }
                };
                let info =
                    div().id("bar-now").min_w_0().flex().items_center().gap(dp(14.0)).child(cover).child(
                        div()
                            .relative()
                            .top(dp(rise))
                            .opacity(fade)
                            .min_w_0()
                            .max_w(dp(TITLE_MAX_W))
                            .flex()
                            .flex_col()
                            .gap(dp(2.0))
                            .child(
                                div()
                                    .id("bar-title")
                                    .min_w_0()
                                    .id_type(identity::typography::TRACK_TITLE)
                                    .font_weight(crate::theme::geist_weight(600))
                                    .text_size(dp(16.0))
                                    .text_color(ink)
                                    .truncate()
                                    .cursor_pointer()
                                    .hover(|style| style.underline())
                                    .on_press(
                                        cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleNow)),
                                    )
                                    .child(now.title.clone()),
                            )
                            .child(second),
                    );
                let menu_track = now.track.clone();
                let info = with_secondary_click(
                    info,
                    Some(std::rc::Rc::new(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(BarEvent::Menu(Box::new(TrackMenu {
                            track: menu_track.clone(),
                            at: event.position(),
                            from_playlist: None,
                        })));
                    }))),
                );
                track = track.child(info).children(heart_left);
            }
            None => {
                track = track.gap(dp(14.0)).child(Cover::new(COVER).radius(SLEEVE)).child(
                    div()
                        .id_type(identity::typography::BODY)
                        .text_color(soft)
                        .child("Scegli qualcosa da ascoltare"),
                );
            }
        };

        let jam = match &self.jam {
            JamChip::None => None,
            JamChip::Connecting => Some(
                glyph("jam-chip", sprite::ICON_PEOPLE)
                    .loading(true)
                    .tooltip("Jam: connessione in corso…", None)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::OpenJam)))
                    .into_any_element(),
            ),
            JamChip::Live { tip } => Some(
                div()
                    .flex()
                    .items_center()
                    .child(
                        glyph("jam-chip", sprite::ICON_PEOPLE)
                            .tooltip(tip.clone(), None)
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::OpenJam))),
                    )
                    .child(Badge::new("Live", BadgeKind::Live).look(look))
                    .into_any_element(),
            ),
        };
        let volume_core = self.core.clone();
        let commit_core = self.core.clone();
        let mute_core = self.core.clone();
        // The volume (D-024): a glyph by level, centred on its 36 dp target, that mutes; then its line.
        let volume_group = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .ml(dp(identity::space::S2))
            .child(
                glyph("mute", volume_icon(volume, muted))
                    .tooltip(if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" }, None)
                    .on_click(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
            )
            .when(plan.slider, |group| {
                group.child(
                    ProgressBar::slider("volume", volume)
                        .neutral()
                        .look(look)
                        .width(VOLUME_LINE)
                        .label(|fraction| format!("{}%", (fraction * 100.0).round()))
                        .on_change(move |level, _, cx| {
                            volume_core.read(cx).playback(PlaybackCmd::Volume(level))
                        })
                        .on_commit(move |_, _, cx| commit_core.read(cx).playback(PlaybackCmd::Save)),
                )
            });
        let connect_tip: SharedString = match remote {
            Some(target) => format!("In riproduzione su {}", target.name).into(),
            None => "Connetti a un dispositivo".into(),
        };
        let connect_pill = remote.filter(|_| plan.extras).map(|target| {
            div()
                .id("bar-connect-pill")
                .flex_none()
                .h(dp(28.0))
                .px(dp(identity::space::S3))
                .rounded_full()
                .bg(md::c(planes.chosen))
                .flex()
                .items_center()
                .gap(dp(6.0))
                .cursor_pointer()
                .on_press(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleConnect)))
                .child(icons::Icon::new(icons::SPEAKER, md::c(planes.mark)).size(15.0))
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(ink)
                        .max_w(dp(140.0))
                        .truncate()
                        .child(format!("Su {}", target.name)),
                )
        });
        let actions = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            .gap(dp(2.0))
            .children(heart_right)
            .children(connect_pill)
            .when(plan.extras, |row| row.children(jam).children(video))
            .when(plan.connect, |row| {
                row.child(
                    glyph("connect-toggle", icons::ICON_SPEAKER)
                        .selected(self.lit.connect || remote.is_some())
                        .tooltip(connect_tip, None)
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleConnect))),
                )
            })
            .when(plan.lyrics, |row| {
                row.child(
                    glyph("lyrics-toggle", sprite::ICON_LYRICS)
                        .selected(self.lit.lyrics)
                        .tooltip("Testo", Some("T"))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleLyrics))),
                )
            })
            .when(plan.queue, |row| {
                row.child(
                    glyph("queue-toggle", sprite::ICON_QUEUE)
                        .selected(self.lit.queue)
                        .tooltip("Coda", Some("Q"))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleQueue))),
                )
            })
            .child(volume_group)
            .child(
                glyph("focus-toggle", sprite::ICON_FOCUS)
                    .icon_on(sprite::ICON_FULLSCREEN_EXIT)
                    .on_style(OnStyle::Active)
                    .selected(self.stage)
                    .tooltip(if self.stage { "Riduci" } else { "Schermo intero" }, Some("F"))
                    .disabled(self.now.is_none())
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleFocus))),
            );

        // The slab lies on the table of the page that is open; what is on it is in the song's world.
        div().id("player-bar").relative().size_full().px(dp(GAP)).pb(dp(GAP)).child(probe).child(
            div()
                .relative()
                .size_full()
                .lacquer()
                .px(dp(PAD_INSIDE))
                .flex()
                .items_center()
                .child(track)
                .child(centre)
                .child(actions),
        )
    }
}

/// The bar's height: its slab, and the gap from the window's edge.
pub const BAR_H: f32 = 92.0 + GAP;
/// From the window's edge to the first control: the gap and the air inside the slab.
const PAD_INSIDE: f32 = 16.0;
const PAD: f32 = GAP + PAD_INSIDE;
/// The sleeve's side, and the room it takes with its record out.
const COVER: f32 = 60.0;
const SLEEVE_ROOM: f32 = 84.0;
/// The play key and its glyph.
const PLAY_KEY: f32 = 48.0;
const PLAY_GLYPH: f32 = 24.0;
/// Previous and next, and their glyphs.
const TRANSPORT_BUTTON: f32 = 40.0;
const STEP_GLYPH: f32 = 23.0;
/// The transport row's height, and the seek row's under it.
const TRANSPORT_H: f32 = 48.0;
const SEEK_ROW_H: f32 = crate::components::progress::SOLCO_H;
/// How often the bar is drawn while the sound moves it.
const LIVE_STEP_MS: u64 = 80;
/// The small secondary buttons: shuffle, repeat, the heart, the actions and the volume glyph.
const SMALL_BUTTON: f32 = 36.0;
/// Every other glyph of the bar has one size (D-020).
const GLYPH: f32 = 21.0;
/// The volume line.
const VOLUME_LINE: f32 = 96.0;
/// A time's cell: `0:00` to `99:59` and `h:mm:ss` fit.
const TIME_W: f32 = 44.0;
/// How far the title and artist rise in on a track change.
const TEXT_RISE: f32 = 12.0;
/// The title's widest, so the heart stays beside it and not at the far end of a wide zone.
const TITLE_MAX_W: f32 = 340.0;

#[cfg(test)]
mod tests {
    use psytify_core::jam::Member;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn controls_give_way_as_the_bar_narrows() {
        let wide = plan(1440.0, 2);
        assert!(
            wide.slider
                && wide.extras
                && wide.connect
                && wide.lyrics
                && wide.queue
                && wide.times
                && wide.shuffle_repeat,
            "{wide:?}"
        );
        assert!(wide.heart_left);
        let count = |p: Plan| {
            [p.slider, p.extras, p.lyrics, p.queue, p.shuffle_repeat, p.times, p.heart_left]
                .iter()
                .filter(|b| **b)
                .count()
        };
        let mut last = plan(1440.0, 2);
        let mut w = 1440.0;
        while w > 400.0 {
            w -= 10.0;
            let p = plan(w, 2);
            assert!(count(p) <= count(last), "monotone at {w}");
            last = p;
        }
        // The window's least width keeps the transport, the lyrics and the queue.
        let least = plan(psytify_design::tokens::size::WINDOW_MIN_W, 2);
        assert!(
            least.connect
                && least.lyrics
                && least.queue
                && least.shuffle_repeat
                && least.times
                && least.heart_left
        );
        assert!(!plan(640.0, 0).slider, "the line goes first");
        assert!(
            !plan(400.0, 0).shuffle_repeat && !plan(400.0, 0).times,
            "then shuffle, repeat and the times"
        );
    }

    #[test]
    fn the_zones_never_overflow_the_bar() {
        // The centre column and the two sides, at their least, fit the width at every size the plan accepts.
        for width in (400..=2600).step_by(20) {
            let width = width as f32;
            let p = plan(width, 2);
            let side = ((width - p.centre_w) / 2.0 - PAD).max(0.0);
            let right_least = 2.0 * BUTTON_W + 8.0 + if p.heart_left { 0.0 } else { BUTTON_W };
            if width >= 640.0 {
                assert!(side >= right_least - 0.01, "the right zone's least at {width}: {side}");
                assert!(side >= LEFT_LEAST - 0.01, "the left zone's least at {width}: {side}");
            }
            assert!(p.centre_w >= CENTRE_MIN && p.centre_w <= CENTRE_MAX);
        }
    }

    #[test]
    fn the_volume_glyph_follows_the_level() {
        assert_eq!(volume_icon(0.0, false), sprite::ICON_MUTE);
        assert_eq!(volume_icon(0.8, true), sprite::ICON_MUTE, "muted at any level");
        assert_eq!(volume_icon(0.3, false), sprite::ICON_VOLUME_LOW);
        assert_eq!(volume_icon(0.5, false), sprite::ICON_VOLUME);
        assert_eq!(volume_icon(1.0, false), sprite::ICON_VOLUME);
    }

    #[test]
    fn the_jam_mark_follows_the_phase_of_the_jam() {
        assert_eq!(jam_chip(&JamView::default()), JamChip::None);
        let connecting = JamView { phase: JamPhase::Connecting, ..JamView::default() };
        assert_eq!(jam_chip(&connecting), JamChip::Connecting);
        let member = |n: u128| Member { id: Uuid::from_u128(n), name: format!("m{n}") };
        let mut open = JamView {
            phase: JamPhase::Open,
            code: Some("K7Q2MX".to_owned()),
            members: Arc::from(vec![member(1)]),
            ..JamView::default()
        };
        assert_eq!(jam_chip(&open), JamChip::Live { tip: "Jam K7Q2MX · 1 persona".into() });
        open.members = Arc::from(vec![member(1), member(2), member(3)]);
        assert_eq!(jam_chip(&open), JamChip::Live { tip: "Jam K7Q2MX · 3 persone".into() });
    }
}
