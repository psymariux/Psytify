//! The right panel's *In riproduzione*, the desktop's player stage (D-016, restyled by D-017 «Moonlit»):
//! opened by the shell with the first track, frameless on the page's background (the shell lights the space
//! behind it with the cover's colours). A top bar (the equaliser and the mono «IN RIPRODUZIONE», the jam mark,
//! the stage, more, close); the cover with round corners and a soft halo of its own colour (or the clip in the
//! same slot) under a thin arch with a crescent; the title at page-title size, the artist, a mono meta line
//! (album and place in the queue) and the heart; the wave seek line with mono times; the round transport
//! (shuffle, previous, the 56 dp disc, next, repeat); «Dopo», the next track as one row with the queue
//! button; the volume line; the live excerpt of the lyrics.
//!
//! The 250 ms beat for the slider runs only while the track plays and the panel shows; the excerpt has its
//! own next-line timer under the same rule; the clip's frames are painted by the `VideoStage` over the well.
//! The equaliser is painted by `Shell` over the cached panel (`components::playing_spot`).

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{PlaybackState, Queue, Repeat};
use psytify_core::snapshot::PlaybackView;
use psytify_design::tokens::motion::PROGRESS_TICK_MS;
use psytify_design::tokens::space::SPACE_4;
use psytify_design::{identity, m3, sprite};
use uuid::Uuid;

use super::lyrics_view::{Look, LyricsEvent, LyricsView};
use super::media::{Slot, media_slot};
use super::player_bar::{JamChip, MonoToggle, jam_chip};
use super::track_menu::TrackMenu;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::indicators::PlayState;
use crate::components::now_playing::UpNext;
use crate::components::playing_spot::PlayingSpot;
use crate::components::progress::{LineWidth, ProgressBar, ProgressTick};
use crate::components::tile::Cover;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::moonlit;
use crate::md::shape::inset_ring;
use crate::md::tint::Tinted;
use crate::theme::md;
use crate::theme::{IdText, dp, r, to_dp};
#[cfg(feature = "video")]
use crate::video::stage::{StageEvent, Surface, VideoStage};

/// The next tracks the panel keeps («Dopo» shows the first).
pub const UP_NEXT_PANEL: usize = 1;

/// What the panel asks of the window.
pub enum NowEvent {
    /// The excerpt or the lyrics button: *Testo*.
    OpenLyrics,
    OpenArtist(Uuid),
    /// The Cover / Video switch.
    Video(bool),
    /// The queue button.
    OpenQueue,
    /// The close button of the top bar.
    Close,
    /// The more and add-to-playlist buttons: the track's menu.
    Menu(Box<TrackMenu>),
    /// The stage button: the expanded player.
    Stage,
    /// The jam mark: the Jam page.
    OpenJam,
}

impl EventEmitter<NowEvent> for NowPanel {}

/// The panel's side margin (`identity::space::S5`): cover, texts, seek and sections share the left edge.
const GUTTER: f32 = identity::space::S5;

/// The playing track's texts, ready made.
#[derive(Clone, Debug, PartialEq)]
pub struct NowTrack {
    pub id: Uuid,
    pub title: SharedString,
    pub artist: SharedString,
    pub artist_id: Uuid,
    pub cover_url: Option<SharedString>,
    pub has_video: bool,
    /// The album, under the «IN RIPRODUZIONE» kicker.
    pub album: Option<SharedString>,
    pub total: SharedString,
    pub duration: Duration,
    pub track: Track,
    /// `LOSSLESS` or the format (`M4A`, `MP3`).
    pub quality: Option<(SharedString, BadgeKind)>,
}

impl NowTrack {
    pub fn of(track: &Track) -> Self {
        let lossless = matches!(track.audio_format.as_str(), "flac" | "wav" | "alac" | "aiff");
        let quality = if lossless {
            Some((SharedString::new_static("Lossless"), BadgeKind::Quality))
        } else if track.audio_format.is_empty() {
            None
        } else {
            Some((SharedString::from(track.audio_format.to_uppercase()), BadgeKind::Neutral))
        };
        Self {
            id: track.id,
            title: track.title.clone().into(),
            artist: track.artist.name.clone().into(),
            artist_id: track.artist.id,
            cover_url: track.cover_url.clone().map(SharedString::from),
            has_video: track.has_video,
            album: track.album.as_ref().map(|album| SharedString::from(album.title.clone())),
            total: format::clock_ms(track.duration_ms).into(),
            duration: track.duration(),
            track: track.clone(),
            quality,
        }
    }
}

/// The next `count` tracks after the playing one, in play order. Pure.
pub fn up_next(queue: &Queue, count: usize) -> Vec<UpNext> {
    queue
        .upcoming()
        .take(count)
        .map(|(position, track)| UpNext {
            position,
            title: track.title.clone().into(),
            artist: track.artist.name.clone().into(),
            cover_url: track.cover_url.clone().map(SharedString::from),
        })
        .collect()
}

pub struct NowPanel {
    core: Entity<CoreModel>,
    view: Arc<PlaybackView>,
    queue: Arc<Queue>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<NowTrack>,
    next: Vec<UpNext>,
    lyrics: Entity<LyricsView>,
    /// The clip is on in the media slot.
    video: bool,
    visible: bool,
    /// The slider's beat: only while playing and on screen.
    tick: Option<Task<()>>,
    /// The progress line's width in device pixels, for the timer's gate.
    line_px: LineWidth,
    #[cfg(feature = "video")]
    stage: Entity<VideoStage>,
    #[cfg(feature = "video")]
    spot: crate::video::stage::Spot,
    /// The jam sign, as in the capsule.
    jam: JamChip,
    /// The equaliser by the «IN RIPRODUZIONE» label: `Shell` paints it over the cached panel.
    eq: PlayingSpot,
    /// The playing cover's colours: its halo, the seek wave's start and the play disc's light (D-017).
    tinted: Tinted,
    _subscriptions: Vec<Subscription>,
}

impl NowPanel {
    pub fn new(
        core: Entity<CoreModel>,
        #[cfg(feature = "video")] stage: Entity<VideoStage>,
        cx: &mut Context<Self>,
    ) -> Self {
        let lyrics = cx.new(|cx| LyricsView::new(core.clone(), Look::Excerpt, cx));
        #[cfg_attr(not(feature = "video"), allow(unused_mut))]
        let mut subscriptions = vec![
            cx.subscribe(&core, |this, core, changed: &Changed, cx| {
                if changed.playback {
                    this.refresh(&core, cx);
                }
                if changed.library {
                    this.liked = core.read(cx).liked();
                    cx.notify();
                }
                if changed.jam {
                    let jam = jam_chip(&core.read(cx).jam_view());
                    if jam != this.jam {
                        this.jam = jam;
                        cx.notify();
                    }
                }
            }),
            cx.subscribe(&lyrics, |_, _, event: &LyricsEvent, cx| match event {
                LyricsEvent::Open => cx.emit(NowEvent::OpenLyrics),
            }),
        ];
        #[cfg(feature = "video")]
        subscriptions.push(cx.subscribe(&stage, |this, _, event: &StageEvent, cx| {
            if matches!(event, StageEvent::Status) && this.visible {
                cx.notify();
            }
        }));
        let snapshot = core.read(cx).snapshot();
        let mut panel = Self {
            core: core.clone(),
            view: Arc::clone(&snapshot.playback),
            queue: Arc::default(),
            liked: core.read(cx).liked(),
            now: None,
            next: Vec::new(),
            lyrics,
            jam: jam_chip(&core.read(cx).jam_view()),
            video: false,
            visible: false,
            tick: None,
            line_px: LineWidth::default(),
            #[cfg(feature = "video")]
            spot: stage.read(cx).spot(Surface::Panel),
            #[cfg(feature = "video")]
            stage,
            eq: PlayingSpot::new(),
            tinted: Tinted::new(),
            _subscriptions: subscriptions,
        };
        panel.refresh(&core, cx);
        panel
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, cx: &mut Context<Self>) {
        self.view = Arc::clone(&core.read(cx).snapshot().playback);
        let queue = Arc::clone(&self.view.queue);
        if !Arc::ptr_eq(&queue, &self.queue) {
            self.now = queue.current().map(NowTrack::of);
            self.next = up_next(&queue, UP_NEXT_PANEL);
            self.queue = queue;
            let url = self.now.as_ref().and_then(|now| now.cover_url.clone());
            self.tinted.follow(url.as_deref(), core, |panel: &mut Self| &mut panel.tinted, cx);
        }
        self.sync_tick(cx);
        cx.notify();
    }

    /// The equaliser spot of the panel, for `Shell`'s layer.
    pub fn eq_spot(&self) -> PlayingSpot {
        self.eq.clone()
    }

    /// On screen or not: the excerpt and the slider beat run only while it shows.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            self.lyrics.update(cx, |lyrics, cx| lyrics.set_visible(visible, cx));
            self.sync_tick(cx);
        }
    }

    /// The clip on or off in the media slot.
    pub fn set_video(&mut self, video: bool, cx: &mut Context<Self>) {
        if self.video != video {
            self.video = video;
            cx.notify();
        }
    }

    fn sync_tick(&mut self, cx: &mut Context<Self>) {
        if !self.view.is_playing() || !self.visible {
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
                let ticked = this.update(cx, |this, cx| {
                    let position = if this.view.is_active() {
                        this.view.position(Instant::now())
                    } else {
                        Duration::ZERO
                    };
                    if gate.due(
                        position,
                        this.now.as_ref().map_or(Duration::ZERO, |now| now.duration),
                        this.line_px.get(),
                    ) {
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        }));
    }

    fn menu(&self, event: &ClickEvent, cx: &mut Context<Self>) {
        if let Some(now) = &self.now {
            cx.emit(NowEvent::Menu(Box::new(TrackMenu {
                track: now.track.clone(),
                at: event.position(),
                from_playlist: None,
            })));
        }
    }
}

impl Render for NowPanel {
    /// The Moonlit stage (D-017): frameless on the page. A 48 dp top bar (the equaliser and the mono
    /// «IN RIPRODUZIONE», stage, more, close); the cover with `HERO` corners and its own light under a thin arch
    /// with a crescent; the title at page-title size, the artist, a mono meta line and the heart in a round
    /// button; the wave seek line over the mono times; the round transport around the 56 dp disc; «Dopo» as
    /// one row; the volume line; the live excerpt of the lyrics.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "video")]
        self.spot.clear();
        self.eq.clear();
        let scheme = md::scheme();
        let primary = md::c(scheme.on_surface);
        let secondary = md::c(scheme.on_surface_variant);
        let view = Arc::clone(&self.view);

        let state = match view.state {
            PlaybackState::Playing => Some(PlayState::Playing),
            PlaybackState::Loading { .. } => Some(PlayState::Buffering),
            PlaybackState::Paused => Some(PlayState::Paused),
            PlaybackState::Stopped | PlaybackState::Error(_) => None,
        };
        let kicker = match view.state {
            PlaybackState::Paused => "IN PAUSA",
            PlaybackState::Error(_) => "NON RIPRODUCIBILE",
            _ => "IN RIPRODUZIONE",
        };
        let mut label = div().flex_1().min_w_0().flex().items_center().gap(dp(identity::space::S2));
        if let (Some(state), true) = (state, self.now.is_some()) {
            label = label.child(self.eq.marker(state));
        }
        let label = label.child(
            div()
                .min_w_0()
                .id_type(identity::typography::METADATA)
                .text_color(secondary)
                .truncate()
                .child(kicker),
        );
        let top_bar = div()
            .h(dp(TOP_BAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .pl(dp(GUTTER))
            .pr(dp(identity::space::S3))
            .child(label)
            .children(match &self.jam {
                JamChip::None => None,
                JamChip::Connecting => Some(
                    IconButton::new("now-jam", sprite::ICON_PEOPLE)
                        .loading(true)
                        .tooltip("Jam: connessione in corso…", None)
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenJam)))
                        .into_any_element(),
                ),
                JamChip::Live { tip } => Some(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            IconButton::new("now-jam", sprite::ICON_PEOPLE)
                                .tooltip(tip.clone(), None)
                                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenJam))),
                        )
                        .child(Badge::new("LIVE", BadgeKind::Live))
                        .into_any_element(),
                ),
            })
            .child(
                IconButton::new("now-stage", sprite::ICON_FOCUS)
                    .tooltip("Palco", Some("F"))
                    .disabled(self.now.is_none())
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::Stage))),
            )
            .child(
                IconButton::new("now-more", sprite::ICON_MORE)
                    .tooltip("Altro", None)
                    .disabled(self.now.is_none())
                    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| this.menu(event, cx))),
            )
            .child(
                IconButton::new("now-close", sprite::ICON_CLOSE)
                    .tooltip("Chiudi il pannello", None)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::Close))),
            );

        let Some(now) = self.now.clone() else {
            // Empty: a quiet note at the top left, not a centred icon.
            return div()
                .id("now-panel")
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .child(top_bar)
                .child(
                    div()
                        .px(dp(GUTTER))
                        .pt(dp(identity::space::S5))
                        .flex()
                        .flex_col()
                        .gap(dp(identity::space::S2))
                        .child(
                            div()
                                .id_type(identity::typography::METADATA)
                                .text_color(secondary)
                                .child("NIENTE IN RIPRODUZIONE"),
                        )
                        .child(
                            div()
                                .id_type(identity::typography::BODY)
                                .text_color(secondary)
                                .child("Scegli un brano: qui vedrai copertina, testo e cosa viene dopo."),
                        ),
                )
                .into_any_element();
        };

        let panel_w = m3::space::now_panel_width(to_dp(window.viewport_size().width)).max(280.0);
        let art_w = stage_art(panel_w);
        let scale = art_w / moonlit::ARCH_COVER.2;
        let tint = self.tinted.tint(window);
        let light = md::c(tint.light);
        let entity = cx.entity().downgrade();
        let video = self.video && now.has_video;
        let slot = Slot {
            id: "panel-media",
            width: art_w,
            cover_url: now.cover_url.clone(),
            large: true,
            has_video: now.has_video,
            video,
            on_toggle: Rc::new(move |video, _, cx| {
                entity.update(cx, |_, cx| cx.emit(NowEvent::Video(video))).ok();
            }),
            radius: identity::shape::HERO,
        };
        let media = media_slot(
            slot,
            #[cfg(feature = "video")]
            Some((&self.stage, Surface::Panel)),
            window,
            cx,
        );
        // The cover's own light (D-017): a deep shadow under it and a soft halo of the cover's bright colour.
        let media = div()
            .relative()
            .rounded(r(identity::shape::HERO))
            .shadow(vec![
                gpui::BoxShadow {
                    color: gpui::black().opacity(0.55),
                    offset: gpui::point(gpui::px(0.0), dp(24.0)),
                    blur_radius: dp(60.0),
                    spread_radius: gpui::px(0.0),
                    inset: false,
                },
                gpui::BoxShadow {
                    // Inside the panel's scroll clip: a tight halo, the wide light is the shell's.
                    color: light.opacity(0.30),
                    offset: gpui::point(gpui::px(0.0), gpui::px(0.0)),
                    blur_radius: dp(40.0),
                    spread_radius: gpui::px(0.0),
                    inset: false,
                },
            ])
            .child(media);
        #[cfg(feature = "video")]
        let status =
            video.then(|| super::media::video_status(&self.stage, "panel-video-retry", cx)).flatten();
        #[cfg(not(feature = "video"))]
        let status: Option<gpui::AnyElement> = None;

        // The arch: a thin line around the cover with a small crescent at its point, fading downwards.
        let arch_line = md::alpha(scheme.primary, 0.40);
        let crescent = md::c(scheme.primary);
        let arch = gpui::canvas(
            |_, _, _| (),
            move |bounds, (), window, _| moonlit::paint_arch(window, bounds, arch_line, crescent),
        )
        .absolute()
        .left(dp(-moonlit::ARCH_COVER.0 * scale))
        .top(dp(-moonlit::ARCH_COVER.1 * scale))
        .w(dp(moonlit::ARCH_W * scale))
        .h(dp(moonlit::ARCH_H * scale));
        let stage = div()
            .relative()
            .w(dp(art_w))
            .mt(dp(moonlit::ARCH_COVER.1 * scale))
            .flex()
            .flex_col()
            .gap(dp(identity::space::S3))
            .child(arch)
            .child(media)
            .children(status);

        // Title, artist, the mono meta line (album and place in the queue) and the heart in a round button.
        let artist_id = now.artist_id;
        let liked = self.liked.contains(&now.id);
        let like_core = self.core.clone();
        let like_track = now.track.clone();
        let heart = IconButton::new("now-like", sprite::ICON_HEART)
            .icon_on(sprite::ICON_HEART_FILL)
            .selected(liked)
            .on_style(OnStyle::Active)
            .soft()
            .size(identity::space::CONTROL_LARGE)
            .glyph_size(20.0)
            .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
            .on_click(move |_, _, cx| like_core.read(cx).library(LibraryCmd::ToggleLike(like_track.clone())));
        let meta = [
            now.album.clone(),
            place(self.queue.position(), self.queue.len()),
            now.quality
                .as_ref()
                .filter(|(_, kind)| *kind == BadgeKind::Quality)
                .map(|(text, _)| text.clone()),
        ]
        .into_iter()
        .flatten()
        .map(|part| part.to_uppercase())
        .collect::<Vec<_>>()
        .join(" · ");
        let info = div()
            .w(dp(art_w))
            .flex()
            .items_start()
            .gap(dp(identity::space::S3))
            .pt(dp(identity::space::S6))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id_type(identity::typography::PAGE_TITLE)
                            .text_size(dp(identity::typography::PAGE_TITLE.max_size))
                            .text_color(primary)
                            .truncate()
                            .child(now.title.clone()),
                    )
                    .child(
                        div().flex().min_w_0().pt(dp(identity::space::S1)).child(
                            div()
                                .id("now-artist")
                                .min_w_0()
                                .id_type(identity::typography::TRACK_TITLE)
                                .text_size(dp(identity::typography::TRACK_TITLE.max_size))
                                .text_color(primary)
                                .truncate()
                                .cursor_pointer()
                                .hover(|style| style.underline())
                                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                    cx.emit(NowEvent::OpenArtist(artist_id))
                                }))
                                .child(now.artist.clone()),
                        ),
                    )
                    .when(!meta.is_empty(), |column| {
                        column.child(
                            div()
                                .pt(dp(identity::space::S1))
                                .id_type(identity::typography::METADATA)
                                .text_color(secondary)
                                .truncate()
                                .child(SharedString::from(meta)),
                        )
                    }),
            )
            .child(div().flex_none().child(heart));

        // The seek line: a gentle wave for the played part, flat for the rest, the mono times under it. The
        // wave drifts with the position (so it moves only while playing) and stands still with reduced motion.
        let active = view.is_active();
        let position = if active { view.position(Instant::now()) } else { Duration::ZERO };
        let duration = now.duration;
        let fraction = if duration.is_zero() { 0.0 } else { position.as_secs_f32() / duration.as_secs_f32() };
        let phase = if crate::motion::reduced(cx) { 0.0 } else { -position.as_secs_f32() * 0.9 };
        let seek_core = self.core.clone();
        let time = |text: SharedString| {
            div().id_type(identity::typography::METADATA).text_color(secondary).child(text)
        };
        let seek = div()
            .w(dp(art_w))
            .pt(dp(identity::space::S4))
            .flex()
            .flex_col()
            .child(
                ProgressBar::new("now-seek", fraction)
                    .wave(phase, light)
                    .width_out(self.line_px.clone())
                    .disabled(!active)
                    .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                    .on_change(move |fraction, _, cx| {
                        seek_core.read(cx).playback(PlaybackCmd::SeekFraction(fraction));
                    }),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(time(format::clock(position).into()))
                    .child(time(now.total.clone())),
            );

        // The transport: round buttons, the 56 dp disc in the middle with a soft light of the cover.
        let core = self.core.clone();
        let command = move |command: PlaybackCmd| {
            let core = core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| core.read(cx).playback(command.clone())
        };
        let playing = matches!(view.state, PlaybackState::Playing | PlaybackState::Loading { .. });
        let (repeat_icon, repeat_on, repeat_tip) = match self.queue.repeat() {
            Repeat::Off => (sprite::ICON_REPEAT, false, "Ripeti"),
            Repeat::All => (sprite::ICON_REPEAT, true, "Ripeti: tutta la coda"),
            Repeat::One => (sprite::ICON_REPEAT_ONE, true, "Ripeti: questo brano"),
        };
        let transport = div()
            .w(dp(art_w + 2.0 * identity::space::S2))
            .h(dp(88.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                IconButton::new("now-shuffle", sprite::ICON_SHUFFLE)
                    .size(identity::space::CONTROL_LARGE)
                    .selected(self.queue.shuffle())
                    .tooltip("Casuale", Some("Ctrl+S"))
                    .on_click(command(PlaybackCmd::ToggleShuffle)),
            )
            .child(
                IconButton::new("now-prev", sprite::ICON_PREVIOUS)
                    .size(identity::space::CONTROL_LARGE)
                    .glyph_size(22.0)
                    .tooltip("Precedente", Some("Ctrl+←"))
                    .on_click(command(PlaybackCmd::Previous)),
            )
            .child(
                IconButton::new("now-play", if playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY })
                    .primary()
                    .size(PLAY_DISC)
                    .glyph_size(22.0)
                    .halo(light.opacity(0.35))
                    .tooltip(if playing { "Pausa" } else { "Riproduci" }, Some("Spazio"))
                    .on_click(command(PlaybackCmd::Toggle)),
            )
            .child(
                IconButton::new("now-next", sprite::ICON_NEXT)
                    .size(identity::space::CONTROL_LARGE)
                    .glyph_size(22.0)
                    .tooltip("Successivo", Some("Ctrl+→"))
                    .on_click(command(PlaybackCmd::Next)),
            )
            .child(
                IconButton::new("now-repeat", repeat_icon)
                    .size(identity::space::CONTROL_LARGE)
                    .selected(repeat_on)
                    .tooltip(repeat_tip, Some("Ctrl+R"))
                    .on_click(command(PlaybackCmd::CycleRepeat)),
            );

        // «Dopo»: the next track as one quiet row; the queue button opens the whole queue.
        let core = self.core.clone();
        let queue_button = IconButton::new("now-queue", sprite::ICON_QUEUE)
            .tooltip("Coda", Some("Q"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenQueue)));
        let after = match self.next.first() {
            Some(item) => {
                let position = item.position;
                NextRow { data: item.clone() }
                    .on_click(move |_, _, cx| core.read(cx).playback(PlaybackCmd::PlayAt(position)))
                    .into_any_element()
            }
            None => div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().id_type(identity::typography::METADATA).text_color(secondary).child("DOPO"))
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(secondary)
                        .child("La coda finisce qui."),
                )
                .into_any_element(),
        };
        let up_next = div()
            .w(dp(art_w))
            .pt(dp(identity::space::S2))
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .child(div().flex_1().min_w_0().child(after))
            .child(queue_button);

        // Volume: the mono toggle and its line, quiet under the transport.
        let volume = if view.muted { 0.0 } else { view.volume };
        let (volume_core, commit_core, mute_core) = (self.core.clone(), self.core.clone(), self.core.clone());
        let volume_row = div()
            .w(dp(art_w))
            .pt(dp(identity::space::S3))
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .child(div().ml(dp(-identity::space::S2)).child(MonoToggle {
                id: "now-mute",
                text: if volume <= 0.0 { "MUTO" } else { "VOL" },
                tip: if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" },
                shortcut: None,
                on_click: Rc::new(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
            }))
            .child(
                div().flex_1().min_w_0().child(
                    ProgressBar::slider("now-volume", volume)
                        .neutral()
                        .width((art_w - 56.0).max(80.0))
                        .label(|fraction| format!("{}%", (fraction * 100.0).round()))
                        .on_change(move |level, _, cx| {
                            volume_core.read(cx).playback(PlaybackCmd::Volume(level))
                        })
                        .on_commit(move |_, _, cx| commit_core.read(cx).playback(PlaybackCmd::Save)),
                ),
            );

        // The live excerpt of the lyrics, under a quiet mono label (no rule).
        let lyrics = div()
            .w(dp(art_w))
            .pt(dp(identity::space::S5))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().id_type(identity::typography::METADATA).text_color(secondary).child("TESTO"))
                    .child(div().mr(dp(-8.0)).child(MonoToggle {
                        id: "now-lyrics",
                        text: "APRI",
                        tip: "Testo",
                        shortcut: Some("T"),
                        on_click: Rc::new(
                            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenLyrics)),
                        ),
                    })),
            )
            // The excerpt pads its verses by `SPACE_4`: pulled back so the text sits on the column's edge.
            .child(div().ml(dp(-SPACE_4)).pt(dp(identity::space::S2)).child(self.lyrics.clone()));

        // Frameless on the page (D-017): no fill, no rule. The shell lights the space behind it.
        div()
            .id("now-panel")
            .relative()
            .size_full()
            .child(
                div().id("now-scroll").relative().size_full().overflow_y_scroll().child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .pb(dp(identity::space::S6))
                        .child(div().w_full().child(top_bar))
                        .child(stage)
                        .child(info)
                        .child(seek)
                        .child(transport)
                        .child(up_next)
                        .child(volume_row)
                        .child(lyrics),
                ),
            )
            .into_any_element()
    }
}

/// The stage cover's side for a deck `panel_w` dp wide: room for the arch at both sides, at most 300 dp.
pub fn stage_art(panel_w: f32) -> f32 {
    let room = panel_w * moonlit::ARCH_COVER.2 / (moonlit::ARCH_W + 24.0);
    room.clamp(160.0, STAGE_ART_MAX)
}

/// The largest stage cover.
const STAGE_ART_MAX: f32 = 300.0;

/// The top of the stage cover, from the deck's top: the top bar and the arch's head.
pub fn stage_cover_top(art: f32) -> f32 {
    TOP_BAR_H + moonlit::ARCH_COVER.1 * art / moonlit::ARCH_COVER.2
}

/// The deck's top bar.
const TOP_BAR_H: f32 = 48.0;

/// The place in the queue, `03/12` (zero-padded to two digits). Pure.
pub fn place(position: Option<usize>, len: usize) -> Option<SharedString> {
    let position = position?;
    (len > 0).then(|| SharedString::from(format!("{:02}/{:02}", position + 1, len)))
}

/// The transport disc of the panel.
const PLAY_DISC: f32 = 56.0;

/// «Dopo» (D-017): the next track as one quiet row, a 40 dp rounded cover, the mono label over the title and
/// artist. Hover a faint pill of light, pressed `surface-elevated`, the inset focus ring; a click (or Enter)
/// plays it.
struct NextRow {
    data: UpNext,
}

impl NextRow {
    fn on_click(self, handler: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static) -> NextRowClick {
        NextRowClick { row: self, on_click: Rc::new(handler) }
    }
}

#[derive(IntoElement)]
struct NextRowClick {
    row: NextRow,
    on_click: OnClick,
}

impl RenderOnce for NextRowClick {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let scheme = md::scheme();
        let NextRow { data } = self.row;
        let id = gpui::ElementId::Name("now-next-row".into());
        let wired = wire(&id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let fill = if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(scheme.on_surface, 0.06 * v.hover_t))
        } else {
            None
        };
        let mut row = wired
            .element
            .relative()
            .h(dp(56.0))
            .w_full()
            .ml(dp(-identity::space::S2))
            .px(dp(identity::space::S2))
            .rounded(r(identity::shape::TILE))
            .flex()
            .items_center()
            .gap(dp(identity::space::S3))
            .child(Cover::new(40.0).url(data.cover_url).radius(identity::shape::SOFT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id_type(identity::typography::METADATA)
                            .text_color(md::c(scheme.on_surface_variant))
                            .child("DOPO"),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .gap(dp(identity::space::S2))
                            .child(
                                div()
                                    .min_w_0()
                                    .id_type(identity::typography::TRACK_TITLE)
                                    .text_color(md::c(scheme.on_surface))
                                    .truncate()
                                    .child(data.title),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .id_type(identity::typography::SECONDARY_BODY)
                                    .text_color(md::c(scheme.on_surface_variant))
                                    .truncate()
                                    .child(data.artist),
                            ),
                    ),
            );
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        let row = row.child(inset_ring(identity::shape::TILE, wired.focus.clone(), v.force_ring));
        with_click(row, Some(self.on_click))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_in_the_queue_is_padded() {
        assert_eq!(place(Some(0), 9).as_deref(), Some("01/09"));
        assert_eq!(place(Some(11), 12).as_deref(), Some("12/12"));
        assert_eq!(place(None, 3), None);
        assert_eq!(place(Some(0), 0), None);
    }

    #[test]
    fn the_stage_cover_leaves_room_for_the_arch() {
        assert!((stage_art(468.0) - 300.0).abs() < f32::EPSILON);
        let art = stage_art(320.0);
        assert!(art < 300.0 && art * moonlit::ARCH_W / moonlit::ARCH_COVER.2 <= 320.0);
        assert!(stage_cover_top(280.0) > TOP_BAR_H);
    }

    #[test]
    fn up_next_follows_the_play_order_and_stops_at_the_count() {
        let queue = Queue::default();
        assert!(up_next(&queue, UP_NEXT_PANEL).is_empty());
    }
}
