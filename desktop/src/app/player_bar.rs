//! The «in riproduzione» bar (72 dp at the bottom): cover, title and artist, the heart; transport and seek bar
//! in the centre; lyrics, queue, volume and the stage on the right (the art direction's order). Every command
//! goes to the core. The cover opens the side panel on *In riproduzione*.
//!
//! With the `video` feature and a track that has a clip, «Videoclip» left of the lyrics button turns the clip
//! on in the side panel's media slot (lit while the clip is on screen).
//!
//! In a jam, left of the lyrics button, the jam mark: the group and the `LIVE` badge, which opens the Jam page;
//! while connecting the group has the loader. It changes only with the phase, the code or the head count.
//!
//! A track change cross-fades the cover in `MOTION_BASE` and raises the title and artist 2 AP, asking for
//! frames only while that runs.
//!
//! The position is not in the snapshot: it comes from `clock.at(now)` at every draw. A 250 ms timer
//! (`PROGRESS_TICK_MS`) checks it and **exists only while playing** and the bar is visible: paused, stopped,
//! loading or under the stage there is no timer and no frame. A tick draws only when the clock's second or a
//! device pixel of the line changes (`ProgressTick`): every frame repaints the whole window.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{PlaybackState, Repeat as QueueRepeat};
use psytify_core::snapshot::{JamPhase, JamView, PlaybackView};
use psytify_design::sprite;
use psytify_design::tokens::motion::{MOTION_BASE, PROGRESS_TICK_MS, ease_out};
use uuid::Uuid;

use super::SidePanel;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::progress::{LineWidth, ProgressBar, ProgressTick};
use crate::components::tile::Cover;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons;
use crate::md::tap::Tap;
use crate::motion::keep_running;
use crate::theme::dp;
use crate::theme::md::{self, MdText};
use psytify_design::m3;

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
            _changes: changes,
        };
        bar.jam = jam_chip(&bar.core.read(cx).jam_view());
        bar.rebuild_now(false);
        bar.sync_tick(cx);
        bar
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
        let t = now.saturating_duration_since(*start).as_secs_f32() * 1000.0 / MOTION_BASE.ms as f32;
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
    /// The reference design's desktop capsule (`MiniPlayer.kt`, flat): `surfaceContainer`, fully rounded, 60 dp high;
    /// the small transport (200 dp), a divider, the track (cover 32, title and artist, the thin progress line
    /// at its foot), a divider, then the heart, the jam, the clip, lyrics, queue, volume and the stage.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let swap = self.swap_progress(Instant::now());
        keep_running(window, swap.is_some());
        let scheme = md::scheme();
        let on = md::c(scheme.on_surface);
        let accent = md::primary();
        let view = Arc::clone(&self.view);
        let active = view.is_active();
        let position = if active { view.position(Instant::now()) } else { Duration::ZERO };
        let duration = self.now.as_ref().map_or(Duration::ZERO, |now| now.duration);
        let fraction = if duration.is_zero() { 0.0 } else { position.as_secs_f32() / duration.as_secs_f32() };
        let elapsed = self.elapsed_label(position);
        let total = self.now.as_ref().map_or_else(|| SharedString::from("0:00"), |now| now.total.clone());

        let queue = &view.queue;
        let playing = matches!(view.state, PlaybackState::Playing | PlaybackState::Loading { .. });
        let (repeat_glyph, repeat_on) = match queue.repeat() {
            QueueRepeat::Off => (icons::REPEAT, false),
            QueueRepeat::All => (icons::REPEAT, true),
            QueueRepeat::One => (icons::REPEAT_ONE, true),
        };
        let volume = if view.muted { 0.0 } else { view.volume };
        let volume_glyph = if volume <= 0.0 {
            icons::VOLUME_OFF
        } else if volume < 0.5 {
            icons::VOLUME_DOWN
        } else {
            icons::VOLUME_UP
        };
        let empty = queue.is_empty();
        let core = self.core.clone();
        let command = move |command: PlaybackCmd| {
            let core = core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| core.read(cx).playback(command.clone())
        };

        let controls = div()
            .w(dp(200.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .child(
                Tap::new("bar-shuffle", icons::SHUFFLE, if queue.shuffle() { accent } else { on })
                    .sized(20.0, 28.0)
                    .tip("Casuale")
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::ToggleShuffle)),
            )
            .child(
                Tap::new("bar-prev", icons::SKIP_PREVIOUS, on)
                    .sized(28.0, 38.0)
                    .tip("Precedente")
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Previous)),
            )
            .child(
                Tap::new("bar-play", if playing { icons::PAUSE } else { icons::PLAY_ARROW }, on)
                    .sized(38.0, 48.0)
                    .tip(if playing { "Pausa" } else { "Riproduci" })
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Toggle)),
            )
            .child(
                Tap::new("bar-next", icons::SKIP_NEXT, on)
                    .sized(28.0, 38.0)
                    .tip("Successivo")
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::Next)),
            )
            .child(
                Tap::new("bar-repeat", repeat_glyph, if repeat_on { accent } else { on })
                    .sized(20.0, 28.0)
                    .tip("Ripeti")
                    .disabled(empty)
                    .on_click(command(PlaybackCmd::CycleRepeat)),
            );
        let divider =
            || div().flex_none().mx(dp(14.0)).w(dp(1.0)).h(dp(28.0)).bg(md::alpha(scheme.on_surface, 0.2));

        // The track: cover, texts and the progress line.
        let open_now = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleNow));
        let mut track =
            div().relative().flex_1().min_w_0().max_w(dp(300.0)).h_full().flex().items_center().gap(dp(10.0));
        match &self.now {
            Some(now) => {
                let mut cover = div()
                    .id("bar-cover")
                    .relative()
                    .flex_none()
                    .size(dp(m3::space::CAPSULE_COVER))
                    .cursor_pointer()
                    .on_click(open_now);
                let fade = swap.unwrap_or(1.0);
                if let (Some(t), Some((old, _))) = (swap, self.swap.as_ref()) {
                    cover = cover.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .opacity(1.0 - t)
                            .child(Cover::new(m3::space::CAPSULE_COVER).url(old.clone())),
                    );
                }
                cover = cover.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .opacity(fade)
                        .child(Cover::new(m3::space::CAPSULE_COVER).url(now.cover_url.clone())),
                );
                let status: gpui::AnyElement = match &view.state {
                    PlaybackState::Error(message) => div()
                        .md(m3::type_::BODY_SMALL)
                        .text_color(md::c(scheme.error))
                        .truncate()
                        .child(SharedString::from(message.clone()))
                        .into_any_element(),
                    _ => {
                        let artist = now.track.artist.id;
                        div()
                            .flex()
                            .min_w_0()
                            .child(
                                div()
                                    .id("bar-artist")
                                    .md(m3::type_::BODY_SMALL)
                                    .text_color(md::alpha(scheme.on_surface, 0.7))
                                    .truncate()
                                    .cursor_pointer()
                                    .hover(|style| style.underline())
                                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                        cx.emit(BarEvent::OpenArtist(artist));
                                    }))
                                    .child(now.artist.clone()),
                            )
                            .into_any_element()
                    }
                };
                track = track.child(cover).child(
                    div()
                        .id("bar-texts")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .cursor_pointer()
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleNow)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(dp(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .md_sized(m3::type_::LABEL_SMALL, 12.0)
                                        .text_color(on)
                                        .truncate()
                                        .child(now.title.clone()),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .md_sized(m3::type_::BODY_SMALL, 10.0)
                                        .text_color(md::alpha(scheme.on_surface, 0.7))
                                        .child(format!("{elapsed} / {total}")),
                                ),
                        )
                        .child(status),
                );
            }
            None => {
                track = track.child(Cover::new(m3::space::CAPSULE_COVER)).child(
                    div()
                        .md(m3::type_::BODY_SMALL)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Nessun brano"),
                );
            }
        }
        let seek_core = self.core.clone();
        track = track.child(
            div().absolute().left_0().right_0().bottom(dp(-2.0)).child(
                ProgressBar::new("seek", fraction)
                    .width_out(self.line_px.clone())
                    .disabled(!active)
                    .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                    .on_change(move |fraction, _, cx| {
                        seek_core.read(cx).playback(PlaybackCmd::SeekFraction(fraction));
                    }),
            ),
        );

        let jam = match &self.jam {
            JamChip::None => None,
            JamChip::Connecting => Some(
                IconButton::new("jam-chip", sprite::ICON_PEOPLE)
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
                            .tooltip(tip.clone(), None)
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::OpenJam))),
                    )
                    .child(Badge::new("LIVE", BadgeKind::Live))
                    .into_any_element(),
            ),
        };
        let heart = self.now.as_ref().map(|now| {
            let liked = self.liked.contains(&now.track.id);
            let track = now.track.clone();
            let core = self.core.clone();
            Tap::new(
                "bar-like",
                if liked { icons::FAVORITE } else { icons::FAVORITE_BORDER },
                if liked { md::c(m3::color::FAVORITE) } else { on },
            )
            .sized(24.0, 40.0)
            .tip(if liked { "Togli dai preferiti" } else { "Mi piace" })
            .on_click(move |_, _, cx| core.read(cx).library(LibraryCmd::ToggleLike(track.clone())))
        });
        let volume_core = self.core.clone();
        let commit_core = self.core.clone();
        let mute_core = self.core.clone();
        let actions = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(2.0))
            .children(heart)
            .children(jam)
            .children(self.video_button(cx))
            .child(
                Tap::new(
                    "lyrics-toggle",
                    icons::LYRICS,
                    if self.panel == Some(SidePanel::Lyrics) { accent } else { on },
                )
                .sized(22.0, 40.0)
                .tip("Testo")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleLyrics))),
            )
            .child(
                Tap::new(
                    "queue-toggle",
                    icons::QUEUE_MUSIC,
                    if self.panel == Some(SidePanel::Queue) { accent } else { on },
                )
                .sized(22.0, 40.0)
                .tip("Coda")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleQueue))),
            )
            .child(
                Tap::new("mute", volume_glyph, on)
                    .sized(22.0, 40.0)
                    .tip(if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" })
                    .on_click(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
            )
            .child(
                div().w(dp(72.0)).flex_none().child(
                    ProgressBar::slider("volume", volume)
                        .label(|fraction| format!("{}%", (fraction * 100.0).round()))
                        .on_change(move |level, _, cx| {
                            volume_core.read(cx).playback(PlaybackCmd::Volume(level))
                        })
                        .on_commit(move |_, _, cx| commit_core.read(cx).playback(PlaybackCmd::Save)),
                ),
            )
            .child(
                Tap::new("focus-toggle", icons::OPEN_IN_FULL, on)
                    .sized(20.0, 40.0)
                    .tip("Palco")
                    .disabled(self.now.is_none())
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BarEvent::ToggleFocus))),
            );

        div()
            .id("capsule")
            .size_full()
            .rounded_full()
            // In glass the window draws the capsule's pane under this view.
            .when(!crate::style::glass(), |capsule| {
                capsule
                    .bg(md::c(scheme.surface_container))
                    .border_1()
                    .border_color(md::alpha(scheme.outline_variant, 0.4))
            })
            .flex()
            .items_center()
            .px(dp(16.0))
            .child(controls)
            .child(divider())
            .child(track)
            .child(divider())
            .child(actions)
    }
}

#[cfg(test)]
mod tests {
    use psytify_core::jam::Member;
    use uuid::Uuid;

    use super::*;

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
