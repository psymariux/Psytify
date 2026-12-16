//! The player bar (D-024, after D-016 / D-017 «Moonlit» / D-020 «hybrid transport»): the one persistent control
//! of the desktop player. It spans the foot of the window, under the sidebar, the page and the right panel, and
//! it is always there: with the Now deck open, with the queue or the lyrics, with the stage (F) open. The shell
//! gives it a row of its own (`BAR_H` dp), so nothing slides over it and no panel covers or moves it.
//!
//! Three zones on one row, the centre truly centred:
//! - left: the 56 dp cover and the title over the artist (a click opens the *In riproduzione* deck), the heart;
//! - centre: the transport (shuffle, light previous, the dark play pill, light next, repeat; D-020) over the seek
//!   line with the mono times at its ends. The line is the classic seek line (D-031): straight, it fills while the track plays
//!   and stands still when paused or with reduced motion;
//! - right: jam and clip (when there are any), lyrics, queue, the stage, then the volume: a Lucide glyph by level
//!   (it mutes) and its line.
//!
//! The controls give way as the window narrows (`plan`): the volume line, the jam and clip buttons, shuffle and
//! repeat, the mono times; the heart moves to the right zone when the left one is too short. Every command goes
//! to the core.
//!
//! A track change cross-fades the cover in the component timing (`identity::motion::COMPONENT`, 210 ms) and raises
//! the title and artist 4 dp; reduced motion cuts it.
//!
//! The position is not in the snapshot: `PositionTrack` draws it from the core's clock at every frame, eased when
//! the core re-anchors, held on a seek's target until the core answers. While the track plays and the bar shows,
//! each draw asks for the next frame (`keep_running`), so the line and the times move with the audio,
//! not in 250 ms steps; paused, stopped or hidden there is no frame.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{Clock, PlaybackState, Repeat as QueueRepeat};
use psytify_core::snapshot::{ConnectView, JamPhase, JamView, PlaybackView};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::motion::ease_out;
use uuid::Uuid;

use super::SidePanel;
use super::track_menu::TrackMenu;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::with_secondary_click;
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::progress::{PositionTrack, ProgressBar, fraction_of, seeker};
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons;
use crate::motion::keep_running;
use crate::theme::md;
use crate::theme::{IdText, dp};

/// What the bar asks of the window.
pub enum BarEvent {
    ToggleQueue,
    /// The lyrics button: the side panel on *Testo*.
    ToggleLyrics,
    /// The Connect button: the side panel on *Connect*.
    ToggleConnect,
    /// The cover: the side panel on *In riproduzione*.
    ToggleNow,
    /// The stage (F).
    ToggleFocus,
    /// The playing track's artist name: opens the artist page.
    OpenArtist(uuid::Uuid),
    /// The jam mark: opens the Jam page.
    OpenJam,
    /// Right click on the playing track info: opens its track menu.
    Menu(Box<TrackMenu>),
    /// «Videoclip»: the clip in the media slot, `video` feature only.
    #[cfg(feature = "video")]
    ToggleVideo,
    /// «Videoclip» with Shift: the clip fills the stage.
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

/// The volume glyph for a level (Lucide `volume-x`, `volume-1`, `volume-2`): muted or silent, low, loud. Pure.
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
const VOLUME_ROOM: f32 = VOLUME_LINE + 8.0;
/// The left zone's least: the cover, its gap and a title that still reads.
const LEFT_LEAST: f32 = COVER + 12.0 + 72.0;
/// The centre column's range, and its share of the window.
const CENTRE_MIN: f32 = 220.0;
const CENTRE_MAX: f32 = 560.0;
const CENTRE_SHARE: f32 = 0.42;
/// The centre column holds shuffle and repeat from this width, the mono times from the second.
const CENTRE_SHUFFLE: f32 = 340.0;
const CENTRE_TIMES: f32 = 260.0;

/// Which controls fit in a bar `width` dp wide. Pure. `extras` counts the jam and clip buttons that exist.
pub fn plan(width: f32, extras: usize) -> Plan {
    let centre_w = (width * CENTRE_SHARE).clamp(CENTRE_MIN, CENTRE_MAX);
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
    /// «Videoclip», only when the playing track has one.
    #[cfg(feature = "video")]
    fn video_button(&self, cx: &mut Context<Self>) -> Option<IconButton> {
        self.now.as_ref().filter(|now| now.track.has_video && self.video_offered)?;
        Some(
            IconButton::new("video-toggle", sprite::ICON_VIDEO)
                .size(SMALL_BUTTON)
                .glyph_size(GLYPH)
                .selected(self.video_shown)
                .on_style(OnStyle::Active)
                .tooltip("Videoclip · Maiusc: schermo intero", Some("V"))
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
    /// The open side panel (its button is lit).
    panel: Option<SidePanel>,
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
    /// The cover of the track before a change and when the change began: the cross-fade.
    swap: Option<(Option<SharedString>, Instant)>,
    /// The position drawn at each frame.
    position: PositionTrack,
    /// The elapsed time text, rebuilt only when the second changes.
    elapsed: (u64, SharedString),
    /// The jam sign.
    jam: JamChip,
    /// The bar's width in dp (measured at each draw): which controls fit.
    width: f32,
    _changes: Subscription,
}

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
            panel: None,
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
            _changes: changes,
        };
        bar.jam = jam_chip(&bar.core.read(cx).jam_view());
        bar.rebuild_now(false);
        bar
    }

    /// The bar's width, measured at the draw: the controls that do not fit give way.
    fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if (self.width - width).abs() > 0.5 {
            self.width = width;
            cx.notify();
        }
    }

    /// The window says which panel is open (its button lights up).
    pub fn set_panel(&mut self, panel: Option<SidePanel>, cx: &mut Context<Self>) {
        if self.panel != panel {
            self.panel = panel;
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

    /// The playing track's texts; a different track starts the cross-fade from the old cover.
    fn rebuild_now(&mut self, animate: bool) {
        let next = self
            .connect
            .target
            .as_ref()
            .and_then(|target| target.track.as_ref())
            .or_else(|| self.view.queue.current())
            .map(Now::of);
        let old = self.now.as_ref().map(|now| (now.track.id, now.cover_url.clone()));
        let changed = old.as_ref().map(|(id, _)| *id) != next.as_ref().map(|now| now.track.id);
        if animate
            && changed
            && let Some((_, cover)) = old
        {
            self.swap = Some((cover, Instant::now()));
        }
        self.now = next;
    }

    /// Progress of the track-change move (0..=1), or `None` at rest.
    fn swap_progress(&mut self, now: Instant) -> Option<f32> {
        let (_, start) = self.swap.as_ref()?;
        let ms = identity::motion::COMPONENT.default_ms as f32;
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
    /// The bar (D-024): `surface-container-low` over the window's black with a hairline on top, `BAR_H` tall, the
    /// whole width of the window. Left the cover, the strong white title over the artist and the heart; centre
    /// the transport over the classic seek line and its mono times; right the actions and the volume. Lit toggles
    /// are the accent with a dot; the heart stays `text-primary`, filled when liked; every glyph is 20 dp.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let swap = self.swap_progress(now);
        let scheme = md::scheme();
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
        if !animate && is_running && !self.hidden {
            crate::md::anim::request_refresh(
                window,
                cx,
                crate::components::progress::playback_step_ms(position),
            );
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

        // The transport (D-020): the pill is the one filled control; previous and next are light outline
        // glyphs in `text-secondary` with no fill at rest; every target is at least 36 dp.
        let transport = div()
            .flex_none()
            .h(dp(TRANSPORT_H))
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .when(plan.shuffle_repeat, |row| {
                row.child(
                    IconButton::new("bar-shuffle", sprite::ICON_SHUFFLE)
                        .size(small)
                        .glyph_size(GLYPH)
                        .selected(shuffle_on)
                        .tooltip("Casuale", Some("Ctrl+S"))
                        .disabled(empty)
                        .on_click(command(PlaybackCmd::ToggleShuffle)),
                )
            })
            .child(
                IconButton::new("bar-prev", icons::ICON_PREVIOUS_LINE)
                    .size(TRANSPORT_BUTTON)
                    .glyph_size(GLYPH)
                    .tooltip("Precedente", Some("Ctrl+←"))
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Previous)),
            )
            .child(
                div().mx(dp(identity::space::S1)).child(
                    IconButton::new("bar-play", if playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY })
                        .pill(PLAY_PILL_W, md::c(scheme.surface_bright))
                        .size(PLAY_PILL_H)
                        .glyph_size(GLYPH)
                        .tooltip(if playing { "Pausa" } else { "Riproduci" }, Some("Spazio"))
                        .disabled(empty)
                        .on_click(command(PlaybackCmd::Toggle)),
                ),
            )
            .child(
                IconButton::new("bar-next", icons::ICON_NEXT_LINE)
                    .size(TRANSPORT_BUTTON)
                    .glyph_size(GLYPH)
                    .tooltip("Successivo", Some("Ctrl+→"))
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Next)),
            )
            .when(plan.shuffle_repeat, |row| {
                row.child(
                    IconButton::new("bar-repeat", repeat_icon)
                        .size(small)
                        .glyph_size(GLYPH)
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

        // The seek line: the classic line between the two mono times (D-024, D-031). The release asks the core to
        // seek and tells the position it asked for, so the line stays there until the core answers.
        let time = |text: SharedString, end: bool| {
            let cell = div()
                .flex_none()
                .w(dp(TIME_W))
                .flex()
                .id_type(identity::typography::NUMERIC)
                .text_color(md::c(scheme.on_surface_variant));
            if end { cell.justify_start().child(text) } else { cell.justify_end().child(text) }
        };
        let seek = div()
            .flex_none()
            .h(dp(SEEK_ROW_H))
            .w_full()
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .when(plan.times, |row| {
                row.child(time(elapsed.clone(), false).text_color(md::c(scheme.on_surface)))
            })
            .child(
                div().flex_1().min_w_0().child(
                    ProgressBar::new("bar-seek", fraction)
                        .classic()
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
            .child(transport)
            .child(seek);

        // The track: the cover and the strong white title over the artist, then the heart.
        let rise = swap.map_or(0.0, |t| (1.0 - t) * TEXT_RISE);
        let fade = swap.unwrap_or(1.0);
        let heart = self.now.as_ref().map(|now| {
            let liked = self.liked.contains(&now.track.id);
            let track = now.track.clone();
            let core = self.core.clone();
            IconButton::new("bar-like", sprite::ICON_HEART)
                .size(small)
                .glyph_size(GLYPH)
                .icon_on(sprite::ICON_HEART_FILL)
                .selected(liked)
                .on_style(OnStyle::Active)
                .bright()
                .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
                .on_click(move |_, _, cx| core.read(cx).library(LibraryCmd::ToggleLike(track.clone())))
        });
        let (heart_left, heart_right) = if plan.heart_left { (heart, None) } else { (None, heart) };
        let mut track = div().flex_1().min_w_0().h_full().flex().items_center().gap(dp(identity::space::S3));
        match &self.now {
            Some(now) => {
                let mut cover = div()
                    .id("bar-cover")
                    .relative()
                    .flex_none()
                    .size(dp(COVER))
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleNow)));
                cover = with_tooltip(cover, "In riproduzione", None);
                if let (Some(t), Some((old, _))) = (swap, self.swap.as_ref()) {
                    cover = cover.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .opacity(1.0 - t)
                            .child(Cover::new(COVER).url(old.clone()).radius(identity::shape::SOFT)),
                    );
                }
                cover =
                    cover.child(
                        div().absolute().top_0().left_0().opacity(fade).child(
                            Cover::new(COVER).url(now.cover_url.clone()).radius(identity::shape::SOFT),
                        ),
                    );
                let second: gpui::AnyElement = match &view.state {
                    // A failure is a shape and a sentence, never a red paragraph.
                    PlaybackState::Error(message) if remote.is_none() => div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(dp(6.0))
                        .child(div().flex_none().size(dp(6.0)).bg(md::c(scheme.error)))
                        .child(
                            div()
                                .min_w_0()
                                .id_type(identity::typography::SECONDARY_BODY)
                                .text_color(md::c(scheme.on_surface_variant))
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
                            .text_color(md::c(scheme.on_surface_variant))
                            .truncate()
                            .cursor_pointer()
                            .hover(|style| style.underline().text_color(md::c(scheme.on_surface)))
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(BarEvent::OpenArtist(artist));
                            }))
                            .child(now.artist.clone())
                            .into_any_element()
                    }
                };
                let info = div()
                    .id("bar-now")
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(dp(identity::space::S3))
                    .child(cover)
                    .child(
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
                                    .text_size(dp(15.0))
                                    .text_color(md::c(scheme.on_surface))
                                    .truncate()
                                    .cursor_pointer()
                                    .on_click(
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
                track = track.child(Cover::new(COVER).radius(identity::shape::SOFT)).child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Nessun brano"),
                );
            }
        };

        let jam = match &self.jam {
            JamChip::None => None,
            JamChip::Connecting => Some(
                IconButton::new("jam-chip", sprite::ICON_PEOPLE)
                    .size(small)
                    .glyph_size(GLYPH)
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
                        IconButton::new("jam-chip", sprite::ICON_PEOPLE)
                            .size(small)
                            .glyph_size(GLYPH)
                            .tooltip(tip.clone(), None)
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::OpenJam))),
                    )
                    .child(Badge::new("LIVE", BadgeKind::Live))
                    .into_any_element(),
            ),
        };
        let volume_core = self.core.clone();
        let commit_core = self.core.clone();
        let mute_core = self.core.clone();
        // The volume (D-024): a Lucide glyph by level, centred on its 36 dp target, that mutes; then its line.
        let volume_group = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .ml(dp(identity::space::S2))
            .child(
                IconButton::new("mute", volume_icon(volume, muted))
                    .size(small)
                    .glyph_size(GLYPH)
                    .tooltip(if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" }, None)
                    .on_click(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
            )
            .when(plan.slider, |group| {
                group.child(
                    ProgressBar::slider("volume", volume)
                        .neutral()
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
                .h(dp(24.0))
                .px(dp(identity::space::S2))
                .rounded(crate::theme::r(identity::shape::PILL))
                .bg(md::c(scheme.surface_container_high))
                .border_1()
                .border_color(md::c(scheme.primary))
                .flex()
                .items_center()
                .gap(dp(4.0))
                .cursor_pointer()
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleConnect)))
                .child(icons::Icon::new(icons::SPEAKER, md::c(scheme.primary)).size(13.0))
                .child(
                    div()
                        .id_type(identity::typography::METADATA)
                        .text_color(md::c(scheme.primary))
                        .max_w(dp(140.0))
                        .truncate()
                        .child(format!("In riproduzione su {}", target.name)),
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
                    IconButton::new("connect-toggle", icons::ICON_SPEAKER)
                        .size(small)
                        .glyph_size(GLYPH)
                        .selected(self.panel == Some(SidePanel::Connect) || remote.is_some())
                        .tooltip(connect_tip, None)
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleConnect))),
                )
            })
            .when(plan.lyrics, |row| {
                row.child(
                    IconButton::new("lyrics-toggle", sprite::ICON_LYRICS)
                        .size(small)
                        .glyph_size(GLYPH)
                        .selected(self.panel == Some(SidePanel::Lyrics))
                        .tooltip("Testo", Some("T"))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleLyrics))),
                )
            })
            .when(plan.queue, |row| {
                row.child(
                    IconButton::new("queue-toggle", sprite::ICON_QUEUE)
                        .size(small)
                        .glyph_size(GLYPH)
                        .selected(self.panel == Some(SidePanel::Queue))
                        .tooltip("Coda", Some("Q"))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleQueue))),
                )
            })
            .child(
                IconButton::new("focus-toggle", sprite::ICON_FOCUS)
                    .size(small)
                    .glyph_size(GLYPH)
                    .selected(self.stage)
                    .tooltip("Palco", Some("F"))
                    .disabled(self.now.is_none())
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleFocus))),
            )
            .child(volume_group);

        // The bar: `surface-container-low` with the hairline on its top edge, so it reads as the window's foot
        // and not as a card floating over the page (D-024). Flat: no shadow, no glow (D-019).
        div()
            .id("player-bar")
            .relative()
            .size_full()
            .bg(md::c(scheme.surface_container_low))
            .border_t(crate::theme::hairline(window))
            .border_color(md::c(scheme.outline_variant))
            .child(probe)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(dp(PAD))
                    .right(dp(PAD))
                    .flex()
                    .items_center()
                    .child(track)
                    .child(centre)
                    .child(actions),
            )
    }
}

/// The bar's height: the cover and its 16 dp above and below.
pub const BAR_H: f32 = 88.0;
/// The bar's side margin (`identity::space::S5`), aligned with the deck's gutter.
const PAD: f32 = identity::space::S5;
/// The cover side.
const COVER: f32 = 56.0;
/// The play pill (D-020), the one filled control: wider than tall.
const PLAY_PILL_W: f32 = 56.0;
const PLAY_PILL_H: f32 = 40.0;
/// Previous and next: light glyphs on a 44 dp target.
const TRANSPORT_BUTTON: f32 = identity::space::CONTROL_LARGE;
/// The transport row's height, and the seek row's under it.
const TRANSPORT_H: f32 = 44.0;
const SEEK_ROW_H: f32 = 24.0;
/// The small secondary buttons: shuffle, repeat, the heart, the actions and the volume glyph.
const SMALL_BUTTON: f32 = 36.0;
/// Every glyph of the bar has one size (D-020).
const GLYPH: f32 = 20.0;
/// The volume line.
const VOLUME_LINE: f32 = 96.0;
/// A mono time's cell: `0:00` to `99:59` and `h:mm:ss` fit.
const TIME_W: f32 = 40.0;
/// How far the title and artist rise in on a track change.
const TEXT_RISE: f32 = 4.0;
/// The title's widest, so the heart stays beside it and not at the far end of a wide zone.
const TITLE_MAX_W: f32 = 320.0;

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
