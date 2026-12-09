//! The capsule (D-016, restyled by D-017 «Moonlit» and D-020 «hybrid transport»): the desktop player whenever
//! the Now deck is not on screen (a narrow window, the queue or lyrics tab, the panel closed). A calm card on
//! `surface-container-high` with `TILE` corners, at most 760 dp wide and 64 dp tall, centred under the page;
//! flat, no light, no shadow (D-019). The seek line is a thin line along its bottom edge, inset by the corner
//! radius. Left: the 44 dp rounded cover, the title over the artist; then the mono times, the transport (light
//! outline previous and next around the dark play pill, the one filled control) and the round actions (heart,
//! lyrics, queue, volume, stage), every glyph one size. The controls give way as the capsule narrows (`plan`).
//! Every command goes to the core. The cover and the title open the side panel on *In riproduzione*.
//!
//! With the `video` feature and a track that has a clip, «Videoclip» left of the lyrics button turns the clip
//! on in the side panel's media slot (lit while the clip is on screen).
//!
//! In a jam, left of the lyrics button, the jam mark: the group and the `LIVE` badge, which opens the Jam page;
//! while connecting the group has the loader. It changes only with the phase, the code or the head count.
//!
//! A track change cross-fades the cover in the component timing (`identity::motion::COMPONENT`, 210 ms) and
//! raises the title and artist 4 dp, asking for frames only while that runs; reduced motion cuts it.
//!
//! The position is not in the snapshot: it comes from `clock.at(now)` at every draw. A 250 ms timer
//! (`PROGRESS_TICK_MS`) checks it and **exists only while playing** and the bar is visible: paused, stopped,
//! loading or under the stage there is no timer and no frame. A tick draws only when the clock's second or a
//! device pixel of the line changes (`ProgressTick`): every frame repaints the whole window.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas, div,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{PlaybackState, Repeat as QueueRepeat};
use psytify_core::snapshot::{JamPhase, JamView, PlaybackView};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::motion::{PROGRESS_TICK_MS, ease_out};
use psytify_design::tokens::size::SEEK_HIT_H;
use uuid::Uuid;

use super::SidePanel;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::{Preview, wire, with_click};
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::progress::{LineWidth, ProgressBar, ProgressTick};
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons;
use crate::md::shape::focus_ring;
use crate::motion::keep_running;
use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// What the bar asks of the window.
pub enum BarEvent {
    ToggleQueue,
    /// The lyrics button: the side panel on *Testo*.
    ToggleLyrics,
    /// The cover: the side panel on *In riproduzione*.
    ToggleNow,
    /// The stage (F).
    ToggleFocus,
    /// The playing track's artist name: opens the artist page.
    OpenArtist(uuid::Uuid),
    /// The jam mark: opens the Jam page.
    OpenJam,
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

/// What the capsule shows at a width: controls drop in the reverse of this order as it narrows (the jam and
/// clip buttons first, then shuffle and repeat, the volume line, lyrics, queue, the mono times).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub slider: bool,
    pub extras: bool,
    pub lyrics: bool,
    pub queue: bool,
    pub shuffle_repeat: bool,
    pub seek: bool,
}

/// Space of the parts in dp: the frame's insets, the zone gaps and the rule, the cover, the shortest title and
/// the bare transport (previous, the pill, next, with their gaps).
const BASE_W: f32 =
    2.0 * INSET + 4.0 * 12.0 + 13.0 + COVER + 130.0 + 2.0 * TRANSPORT_BUTTON + PLAY_PILL_W + 16.0;
/// A small button and its gap.
const BUTTON_W: f32 = SMALL_BUTTON + 4.0;

/// Which controls fit in `width` dp. Pure. `extras` counts the jam and clip buttons that exist.
pub fn plan(width: f32, extras: usize) -> Plan {
    // Heart, stage and the volume toggle are always there.
    let mut left = width - BASE_W - (TRANSPORT_BUTTON + 2.0) - 2.0 * BUTTON_W - 10.0;
    let mut take = |cost: f32| {
        if left >= cost {
            left -= cost;
            true
        } else {
            left = -1.0;
            false
        }
    };
    // `seek` is the mono times: the position line itself is the top edge and always there.
    let seek = take(96.0);
    let queue = take(BUTTON_W);
    let lyrics = take(BUTTON_W);
    let slider = take(VOLUME_LINE + 6.0);
    let shuffle_repeat = take(2.0 * BUTTON_W);
    let extras_cost = extras as f32 * BUTTON_W;
    let extras_fit = extras == 0 || take(extras_cost);
    Plan { slider, extras: extras_fit, lyrics, queue, shuffle_repeat, seek }
}

impl EventEmitter<BarEvent> for PlayerBar {}

impl PlayerBar {
    /// «Videoclip», only when the playing track has one.
    #[cfg(feature = "video")]
    fn video_button(&self, cx: &mut Context<Self>) -> Option<IconButton> {
        self.now.as_ref().filter(|now| now.track.has_video)?;
        Some(
            IconButton::new("video-toggle", sprite::ICON_VIDEO)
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
    liked: Arc<HashSet<Uuid>>,
    now: Option<Now>,
    /// The open side panel (its button is lit).
    panel: Option<SidePanel>,
    /// The stage covers the bar: no tick.
    hidden: bool,
    /// The clip is on screen somewhere (the «Videoclip» button is lit).
    #[cfg(feature = "video")]
    video_shown: bool,
    /// The cover of the track before a change and when the change began: the cross-fade.
    swap: Option<(Option<SharedString>, Instant)>,
    /// The 250 ms timer: it runs only while the track plays.
    tick: Option<Task<()>>,
    /// The progress line's width in device pixels, for the timer's gate.
    line_px: LineWidth,
    /// The elapsed time text, rebuilt only when the second changes.
    elapsed: (u64, SharedString),
    /// The jam sign.
    jam: JamChip,
    /// The capsule's width in dp (the window sets it): which controls fit.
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
            liked: core.read(cx).liked(),
            core,
            panel: None,
            hidden: false,
            #[cfg(feature = "video")]
            video_shown: false,
            swap: None,
            tick: None,
            line_px: LineWidth::default(),
            elapsed: (u64::MAX, SharedString::default()),
            jam: JamChip::None,
            width: crate::app::CAPSULE_MAX,
            _changes: changes,
        };
        bar.jam = jam_chip(&bar.core.read(cx).jam_view());
        bar.rebuild_now(false);
        bar.sync_tick(cx);
        bar
    }

    /// The window says how wide the capsule is; the controls that do not fit give way.
    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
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

    /// The clip is on screen (or not): lights «Videoclip».
    #[cfg(feature = "video")]
    pub fn set_video_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.video_shown != shown {
            self.video_shown = shown;
            cx.notify();
        }
    }

    /// The immersive view covers the bar (or uncovers it): covered, it has no beat.
    pub fn set_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.hidden != hidden {
            self.hidden = hidden;
            self.sync_tick(cx);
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
            self.sync_tick(cx);
            dirty = true;
        }
        if changed.library {
            self.liked = core.read(cx).liked();
            dirty = true;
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
        let next = self.view.queue.current().map(Now::of);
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

    /// Turns the timer on while it plays (and the bar is visible) and off otherwise.
    fn sync_tick(&mut self, cx: &mut Context<Self>) {
        if !self.view.is_playing() || self.hidden {
            self.tick = None;
            return;
        }
        if self.tick.is_some() {
            return;
        }
        self.tick = Some(cx.spawn(async move |this, cx| {
            let mut gate = ProgressTick::default();
            loop {
                cx.background_executor().timer(Duration::from_millis(u64::from(PROGRESS_TICK_MS))).await;
                let ticked = this.update(cx, |bar, cx| {
                    let position =
                        if bar.view.is_active() { bar.view.position(Instant::now()) } else { Duration::ZERO };
                    let duration = bar.now.as_ref().map_or(Duration::ZERO, |now| now.duration);
                    if gate.due(position, duration, bar.line_px.get()) {
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        }));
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
    /// The capsule (D-020): a calm `surface-container-high` card with `TILE` corners, at most `CAPSULE_MAX_W`
    /// wide and floating above the foot of the page column. The playback position is a thin `text-primary`
    /// line along its bottom edge (seekable). At the left the rounded cover and the strong white title over the
    /// artist; then the mono times, the transport (previous and next as light outline glyphs, the play pill in
    /// `surface-bright`, the one filled control) and the round secondary buttons, every glyph 20 dp. Lit
    /// toggles are the accent with a dot; the heart stays `text-primary`, filled when liked.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let swap = self.swap_progress(Instant::now());
        keep_running(window, swap.is_some());
        let scheme = md::scheme();
        let view = Arc::clone(&self.view);
        let active = view.is_active();
        let position = if active { view.position(Instant::now()) } else { Duration::ZERO };
        let duration = self.now.as_ref().map_or(Duration::ZERO, |now| now.duration);
        let fraction = if duration.is_zero() { 0.0 } else { position.as_secs_f32() / duration.as_secs_f32() };
        let elapsed = self.elapsed_label(position);
        let total = self.now.as_ref().map_or_else(|| SharedString::from("0:00"), |now| now.total.clone());

        let queue = &view.queue;
        let playing = matches!(view.state, PlaybackState::Playing | PlaybackState::Loading { .. });
        let (repeat_icon, repeat_on) = match queue.repeat() {
            QueueRepeat::Off => (sprite::ICON_REPEAT, false),
            QueueRepeat::All => (sprite::ICON_REPEAT, true),
            QueueRepeat::One => (sprite::ICON_REPEAT_ONE, true),
        };
        let volume = if view.muted { 0.0 } else { view.volume };
        let empty = queue.is_empty();
        let core = self.core.clone();
        let command = move |command: PlaybackCmd| {
            let core = core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| core.read(cx).playback(command.clone())
        };

        // The capsule reads its own width at each draw and redraws once if the plan changes.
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
        // glyphs in `text-secondary` with no fill at rest; every target is at least 44 dp.
        let transport = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .when(plan.shuffle_repeat, |row| {
                row.child(
                    IconButton::new("bar-shuffle", sprite::ICON_SHUFFLE)
                        .size(small)
                        .glyph_size(GLYPH)
                        .selected(queue.shuffle())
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
                            match queue.repeat() {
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

        // The playback position (D-020): a thin line along the card's bottom edge, inset by the corner radius,
        // seekable; its hit band straddles the edge so the line sits just inside the card.
        let seek_core = self.core.clone();
        let seek =
            div().absolute().bottom(dp(SEEK_BELOW)).left(dp(CAPSULE_RADIUS)).right(dp(CAPSULE_RADIUS)).child(
                ProgressBar::new("seek", fraction)
                    .line()
                    .bright()
                    .width_out(self.line_px.clone())
                    .disabled(!active)
                    .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                    .on_change(move |fraction, _, cx| {
                        seek_core.read(cx).playback(PlaybackCmd::SeekFraction(fraction));
                    }),
            );
        let times = plan.seek.then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(dp(6.0))
                .id_type(identity::typography::METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .child(div().text_color(md::c(scheme.on_surface)).child(elapsed.clone()))
                .child("/")
                .child(total.clone())
        });

        // The track: the cover with the obi on its edge, the catalogue line, the title and the artist.
        let rise = swap.map_or(0.0, |t| (1.0 - t) * TEXT_RISE);
        let fade = swap.unwrap_or(1.0);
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
                    PlaybackState::Error(message) => div()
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
                track = track.child(cover).child(
                    div()
                        .relative()
                        .top(dp(rise))
                        .opacity(fade)
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(2.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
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
                                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                            cx.emit(BarEvent::ToggleNow)
                                        }))
                                        .child(now.title.clone()),
                                )
                                .child(second),
                        ),
                );
            }
            None => {
                track = track.child(Cover::new(COVER).radius(identity::shape::SOFT)).child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Nessun brano"),
                );
            }
        }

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
        // The heart: `text-primary` outline or fill, never the old pink.
        let heart = self.now.as_ref().map(|now| {
            let liked = self.liked.contains(&now.track.id);
            let track = now.track.clone();
            let core = self.core.clone();
            IconButton::new("bar-like", sprite::ICON_HEART)
                .size(TRANSPORT_BUTTON)
                .glyph_size(GLYPH)
                .icon_on(sprite::ICON_HEART_FILL)
                .selected(liked)
                .on_style(OnStyle::Active)
                .bright()
                .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
                .on_click(move |_, _, cx| core.read(cx).library(LibraryCmd::ToggleLike(track.clone())))
        });
        let volume_core = self.core.clone();
        let commit_core = self.core.clone();
        let mute_core = self.core.clone();
        let vol = MonoToggle {
            id: "mute",
            text: if volume <= 0.0 { "MUTO" } else { "VOL" },
            tip: if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" },
            shortcut: None,
            on_click: Rc::new(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
        };
        let actions = div()
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .gap(dp(2.0))
            .children(heart)
            .when(plan.extras, |row| row.children(jam).children(video))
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
            .child(div().flex_none().ml(dp(identity::space::S1)).child(vol))
            .when(plan.slider, |row| {
                row.child(
                    div().flex_none().mr(dp(identity::space::S1)).child(
                        ProgressBar::slider("volume", volume)
                            .neutral()
                            .width(VOLUME_LINE)
                            .label(|fraction| format!("{}%", (fraction * 100.0).round()))
                            .on_change(move |level, _, cx| {
                                volume_core.read(cx).playback(PlaybackCmd::Volume(level))
                            })
                            .on_commit(move |_, _, cx| commit_core.read(cx).playback(PlaybackCmd::Save)),
                    ),
                )
            })
            .child(
                IconButton::new("focus-toggle", sprite::ICON_FOCUS)
                    .size(small)
                    .glyph_size(GLYPH)
                    .tooltip("Palco", Some("F"))
                    .disabled(self.now.is_none())
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleFocus))),
            );
        // A calm card (D-020): `surface-container-high`, `TILE` corners, no rule, no light, no shadow.
        div()
            .id("capsule")
            .relative()
            .size_full()
            .bg(md::c(scheme.surface_container_high))
            .rounded(dp(CAPSULE_RADIUS))
            .child(probe)
            .child(
                div()
                    .absolute()
                    .top(dp(INSET))
                    .bottom(dp(INSET))
                    .left(dp(INSET))
                    .right(dp(INSET + identity::space::S2))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap(dp(identity::space::S3))
                    .child(track)
                    .children(times)
                    .child(transport)
                    .child(actions),
            )
            .child(seek)
    }
}

/// A mono text button of the player (`VOL` / `MUTO` in the strip, `APRI` and `CODA` in the Now panel): the
/// identity's metadata role in `text-secondary`, rising to `text-primary` on hover over a
/// `surface-container-high` fill, `S` corners, the outset focus ring and a tooltip. A toggle changes its word
/// with the state, so the state is not colour alone.
#[derive(IntoElement)]
pub(super) struct MonoToggle {
    pub id: &'static str,
    pub text: &'static str,
    pub tip: &'static str,
    pub shortcut: Option<&'static str>,
    pub on_click: crate::components::control::OnClick,
}

impl gpui::RenderOnce for MonoToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let id = gpui::ElementId::Name(self.id.into());
        let wired = wire(&id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let mut element = wired
            .element
            .relative()
            .flex_none()
            .h(dp(28.0))
            .px(dp(identity::space::S2))
            .rounded(r(identity::shape::PILL))
            .flex()
            .items_center()
            .id_type(identity::typography::METADATA)
            .text_color(md::c(md::lerp(scheme.on_surface_variant, scheme.on_surface, v.hover_t)))
            .child(self.text)
            .child(focus_ring(identity::shape::PILL, wired.focus.clone()));
        if v.pressed {
            element = element.bg(md::c(scheme.surface_container_highest));
        } else if v.hover_t > 0.0 {
            element = element.bg(md::alpha(scheme.surface_container_high, v.hover_t));
        }
        with_tooltip(
            with_click(element, Some(self.on_click)),
            self.tip,
            self.shortcut.map(SharedString::new_static),
        )
    }
}

/// The capsule's height (the shell gives it this much, `CAPSULE_H` there).
pub const CAPSULE_H: f32 = 64.0;
/// The capsule's widest (the shell centres it in the page column).
pub const CAPSULE_MAX_W: f32 = 760.0;
/// The card's corners (D-020): the tile radius, not a pill.
pub const CAPSULE_RADIUS: f32 = identity::shape::TILE;
/// The content's inset from the card's edge: enough that the cover keeps clear of the seek line on the
/// bottom edge.
const INSET: f32 = 10.0;
/// The cover side (44 dp): the capsule's height inside the frame.
const COVER: f32 = CAPSULE_H - 2.0 * INSET;
/// The play pill (D-020), the one filled control: wider than tall.
const PLAY_PILL_W: f32 = 56.0;
const PLAY_PILL_H: f32 = 40.0;
/// Previous, next and the heart: light glyphs on a 44 dp target.
const TRANSPORT_BUTTON: f32 = identity::space::CONTROL_LARGE;
/// The small secondary buttons.
const SMALL_BUTTON: f32 = 32.0;
/// Every glyph of the capsule has one size (D-020).
const GLYPH: f32 = 20.0;
/// How far the seek line's hit band reaches below the card: its 2 dp line then sits 2 dp inside the edge.
const SEEK_BELOW: f32 = -(SEEK_HIT_H / 2.0 - 3.0);
/// The volume line.
const VOLUME_LINE: f32 = 56.0;
/// How far the title and artist rise in on a track change.
const TEXT_RISE: f32 = 4.0;

#[cfg(test)]
mod tests {
    use psytify_core::jam::Member;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn controls_give_way_as_the_capsule_narrows() {
        let wide = plan(1100.0, 2);
        assert!(wide.slider && wide.extras && wide.lyrics && wide.queue && wide.seek && wide.shuffle_repeat);
        let mut last = plan(1100.0, 2);
        let count = |p: Plan| {
            [p.slider, p.extras, p.lyrics, p.queue, p.shuffle_repeat, p.seek].iter().filter(|b| **b).count()
        };
        let mut w = 1100.0;
        while w > 320.0 {
            w -= 10.0;
            let p = plan(w, 2);
            assert!(count(p) <= count(last), "monotone at {w}");
            last = p;
        }
        assert!(!plan(560.0, 2).slider);
        assert!(!plan(320.0, 0).seek && !plan(320.0, 0).queue);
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
