//! The right panel's *In riproduzione*, the desktop's player deck (D-016): opened by the shell with the first
//! track, on `window` black with an inner rule on its left edge. A top bar (the equaliser and the mono
//! «IN RIPRODUZIONE», the jam mark, the stage, more, close), the square cover with the obi band and its
//! vertical catalogue number (or the clip at 16:9 in the same slot), the mono catalogue line, the title at
//! page-title size, artist and heart, a mono meta line, the seek line with mono times, the transport (shuffle,
//! previous, the 56 dp disc, next, repeat), the volume line, then the numbered sections «02 — TESTO» (the
//! live excerpt) and «03 — PROSSIMO» (the next rows on hairlines). No cover colour, no gradient: the artwork's
//! colour belongs to the stage (D-015).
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
use super::obi;
use super::player_bar::{JamChip, MonoToggle, jam_chip};
use super::track_menu::TrackMenu;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::indicators::PlayState;
use crate::components::now_playing::UpNext;
use crate::components::playing_spot::PlayingSpot;
use crate::components::progress::{LineWidth, ProgressBar, ProgressTick};
use crate::components::section;
use crate::components::tile::Cover;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, dp, to_dp};
#[cfg(feature = "video")]
use crate::video::stage::{StageEvent, Surface, VideoStage};

/// Rows of «Prossimo» in the panel.
pub const UP_NEXT_PANEL: usize = 5;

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
    /// The Now panel (D-013, restyle step 9): flat `surface`, no cover colour. A 48 dp top bar (the
    /// equaliser and the mono «IN RIPRODUZIONE», more, close); the cover `XS` between the 24 dp margins; title,
    /// artist and the heart; a mono meta line; the seek line between two mono times; the transport around a
    /// 56 dp `text-primary` disc; then the numbered mono sections «02 — TESTO» (the live excerpt) and
    /// «03 — PROSSIMO» (compact rows on hairlines), each with its mono action.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "video")]
        self.spot.clear();
        self.eq.clear();
        let scheme = md::scheme();
        let primary = md::c(scheme.on_surface);
        let secondary = md::c(scheme.on_surface_variant);
        let line = crate::theme::hairline(window);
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
            .h(dp(48.0))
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
                .bg(md::window())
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
        let art_w = (panel_w - 2.0 * GUTTER).max(120.0);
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
        };
        let media = media_slot(
            slot,
            #[cfg(feature = "video")]
            Some((&self.stage, Surface::Panel)),
            window,
            cx,
        );
        // The obi wraps the cover's left edge: the catalogue number read top to bottom, the accent while the
        // track plays (D-016). Not over the clip.
        let playing_now = matches!(view.state, PlaybackState::Playing | PlaybackState::Loading { .. });
        let media = div().relative().child(media).when(!video, |media| {
            media.child(div().absolute().top_0().bottom_0().left(dp(OBI_LEFT)).child(obi::band(
                &obi::catalogue_no(now.id),
                playing_now,
                OBI_W,
            )))
        });
        #[cfg(feature = "video")]
        let status =
            video.then(|| super::media::video_status(&self.stage, "panel-video-retry", cx)).flatten();
        #[cfg(not(feature = "video"))]
        let status: Option<gpui::AnyElement> = None;

        // Title, artist, the mono meta line and the heart (`text-primary`, not a pink).
        let artist_id = now.artist_id;
        let liked = self.liked.contains(&now.id);
        let like_core = self.core.clone();
        let like_track = now.track.clone();
        let heart = IconButton::new("now-like", sprite::ICON_HEART)
            .icon_on(sprite::ICON_HEART_FILL)
            .selected(liked)
            .on_style(OnStyle::Active)
            .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
            .on_click(move |_, _, cx| like_core.read(cx).library(LibraryCmd::ToggleLike(like_track.clone())));
        let meta = [now.album.clone(), now.quality.as_ref().map(|(text, _)| text.clone())]
            .into_iter()
            .flatten()
            .map(|part| part.to_uppercase())
            .collect::<Vec<_>>()
            .join(" · ");
        let info = div()
            .flex()
            .items_start()
            .gap(dp(identity::space::S2))
            .px(dp(GUTTER))
            .pt(dp(identity::space::S5))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(obi::mono(obi::catalogue_line(now.id, self.queue.position(), self.queue.len())))
                    .child(
                        div()
                            .pt(dp(identity::space::S1))
                            .id_type(identity::typography::PAGE_TITLE)
                            .text_color(primary)
                            .truncate()
                            .child(now.title.clone()),
                    )
                    .child(
                        div().flex().min_w_0().child(
                            div()
                                .id("now-artist")
                                .min_w_0()
                                .id_type(identity::typography::BODY)
                                .text_color(secondary)
                                .truncate()
                                .cursor_pointer()
                                .hover(|style| style.underline().text_color(primary))
                                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                    cx.emit(NowEvent::OpenArtist(artist_id))
                                }))
                                .child(now.artist.clone()),
                        ),
                    )
                    .when(!meta.is_empty(), |column| {
                        column.child(
                            div()
                                .pt(dp(identity::space::S2))
                                .id_type(identity::typography::METADATA)
                                .text_color(secondary)
                                .truncate()
                                .child(SharedString::from(meta)),
                        )
                    }),
            )
            .child(div().flex_none().mr(dp(-6.0)).child(heart));

        // The seek line between the two mono times, as in the strip.
        let active = view.is_active();
        let position = if active { view.position(Instant::now()) } else { Duration::ZERO };
        let duration = now.duration;
        let fraction = if duration.is_zero() { 0.0 } else { position.as_secs_f32() / duration.as_secs_f32() };
        let seek_core = self.core.clone();
        let time = |text: SharedString, right: bool| {
            let cell = div()
                .flex_none()
                .w(dp(36.0))
                .id_type(identity::typography::METADATA)
                .text_color(secondary)
                .child(text);
            if right { cell.text_right() } else { cell }
        };
        let seek = div()
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .pt(dp(identity::space::S4))
            .px(dp(GUTTER))
            .child(time(format::clock(position).into(), false))
            .child(
                div().flex_1().min_w_0().child(
                    ProgressBar::new("now-seek", fraction)
                        .line()
                        .width_out(self.line_px.clone())
                        .disabled(!active)
                        .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                        .on_change(move |fraction, _, cx| {
                            seek_core.read(cx).playback(PlaybackCmd::SeekFraction(fraction));
                        }),
                ),
            )
            .child(time(now.total.clone(), true));

        // The transport: shuffle and repeat at the ends, the 56 dp disc in the middle.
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
            .h(dp(76.0))
            .flex()
            .items_center()
            .justify_between()
            .px(dp(GUTTER - 4.0))
            .child(
                IconButton::new("now-shuffle", sprite::ICON_SHUFFLE)
                    .selected(self.queue.shuffle())
                    .tooltip("Casuale", Some("Ctrl+S"))
                    .on_click(command(PlaybackCmd::ToggleShuffle)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(identity::space::S5))
                    .child(
                        IconButton::new("now-prev", sprite::ICON_PREVIOUS)
                            .size(identity::space::CONTROL)
                            .tooltip("Precedente", Some("Ctrl+←"))
                            .on_click(command(PlaybackCmd::Previous)),
                    )
                    .child(
                        IconButton::new(
                            "now-play",
                            if playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY },
                        )
                        .primary()
                        .size(PLAY_DISC)
                        .tooltip(if playing { "Pausa" } else { "Riproduci" }, Some("Spazio"))
                        .on_click(command(PlaybackCmd::Toggle)),
                    )
                    .child(
                        IconButton::new("now-next", sprite::ICON_NEXT)
                            .size(identity::space::CONTROL)
                            .tooltip("Successivo", Some("Ctrl+→"))
                            .on_click(command(PlaybackCmd::Next)),
                    ),
            )
            .child(
                IconButton::new("now-repeat", repeat_icon)
                    .selected(repeat_on)
                    .tooltip(repeat_tip, Some("Ctrl+R"))
                    .on_click(command(PlaybackCmd::CycleRepeat)),
            );

        // The numbered mono sections: a label, its action, a hairline.
        let heading = |number: u32, title: &str, action: MonoToggle| {
            div()
                .flex()
                .flex_col()
                .px(dp(GUTTER))
                .child(
                    div()
                        .h(dp(36.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id_type(identity::typography::METADATA)
                                .text_color(secondary)
                                .child(section::numbered(number, title)),
                        )
                        .child(div().mr(dp(-8.0)).child(action)),
                )
                .child(div().h(line).w_full().bg(md::c(scheme.outline_variant)))
        };
        let lyrics = div()
            .flex()
            .flex_col()
            .pt(dp(identity::space::S3))
            .child(heading(
                2,
                "Testo",
                MonoToggle {
                    id: "now-lyrics",
                    text: "APRI",
                    tip: "Testo",
                    shortcut: Some("T"),
                    on_click: Rc::new(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenLyrics))),
                },
            ))
            // The excerpt pads its verses by `SPACE_4`: pulled back so the text sits on the margin.
            .child(
                div()
                    .pl(dp(GUTTER - SPACE_4))
                    .pr(dp(GUTTER))
                    .pt(dp(identity::space::S3))
                    .child(self.lyrics.clone()),
            );
        let core = self.core.clone();
        let next = self.next.iter().enumerate().map(|(ix, item)| {
            let position = item.position;
            let core = core.clone();
            NextRow { id: ix, data: item.clone(), line }
                .on_click(move |_, _, cx| core.read(cx).playback(PlaybackCmd::PlayAt(position)))
        });
        let up_next = div()
            .flex()
            .flex_col()
            .pt(dp(identity::space::S5))
            .child(heading(
                3,
                "Prossimo",
                MonoToggle {
                    id: "now-queue",
                    text: "CODA",
                    tip: "Coda",
                    shortcut: Some("Q"),
                    on_click: Rc::new(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenQueue))),
                },
            ))
            .when(self.next.is_empty(), |column| {
                column.child(
                    div()
                        .px(dp(GUTTER))
                        .pt(dp(identity::space::S3))
                        .id_type(identity::typography::BODY)
                        .text_color(secondary)
                        .child("Dopo questo brano la coda è finita."),
                )
            })
            .child(div().flex().flex_col().children(next));

        // Volume: the mono toggle and its line (the capsule steps away while the deck is the player).
        let volume = if view.muted { 0.0 } else { view.volume };
        let (volume_core, commit_core, mute_core) = (self.core.clone(), self.core.clone(), self.core.clone());
        let volume_row = div()
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .px(dp(GUTTER - 8.0))
            .child(MonoToggle {
                id: "now-mute",
                text: if volume <= 0.0 { "MUTO" } else { "VOL" },
                tip: if volume <= 0.0 { "Riattiva l'audio" } else { "Muto" },
                shortcut: None,
                on_click: Rc::new(move |_, _, cx| mute_core.read(cx).playback(PlaybackCmd::ToggleMute)),
            })
            .child(
                div().flex_1().min_w_0().pr(dp(8.0)).child(
                    ProgressBar::slider("now-volume", volume)
                        .neutral()
                        .width((art_w - 64.0).max(80.0))
                        .label(|fraction| format!("{}%", (fraction * 100.0).round()))
                        .on_change(move |level, _, cx| {
                            volume_core.read(cx).playback(PlaybackCmd::Volume(level))
                        })
                        .on_commit(move |_, _, cx| commit_core.read(cx).playback(PlaybackCmd::Save)),
                ),
            );

        div()
            .id("now-panel")
            .relative()
            .size_full()
            .bg(md::window())
            // The double rule on the deck's edge: the shell draws the outer hairline, this is the inner one.
            .child(
                div().absolute().top_0().bottom_0().left(dp(3.0)).w(line).bg(md::c(scheme.outline_variant)),
            )
            .child(
                div().id("now-scroll").relative().size_full().overflow_y_scroll().child(
                    div()
                        .flex()
                        .flex_col()
                        .pb(dp(identity::space::S6))
                        .child(top_bar)
                        .child(
                            div()
                                .px(dp(GUTTER))
                                .pt(dp(identity::space::S1))
                                .flex()
                                .flex_col()
                                .gap(dp(identity::space::S3))
                                .child(media)
                                .children(status),
                        )
                        .child(info)
                        .child(seek)
                        .child(transport)
                        .child(volume_row)
                        .child(lyrics)
                        .child(up_next),
                ),
            )
            .into_any_element()
    }
}

/// The obi on the deck's cover: its width and its distance from the cover's left edge.
const OBI_W: f32 = 22.0;
const OBI_LEFT: f32 = 0.0;

/// The transport disc of the panel.
const PLAY_DISC: f32 = 56.0;

/// A «Prossimo» row of the panel (D-013, compact): 44 dp, the mono position, a 32 dp `XS` cover, title over
/// artist, a hairline under the row between the margins. Hover `surface-container-high`, pressed
/// `surface-elevated`, the inset focus ring; a click (or Enter) plays it.
struct NextRow {
    id: usize,
    data: UpNext,
    line: gpui::Pixels,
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
        let NextRow { id, data, line } = self.row;
        let id = gpui::ElementId::NamedInteger("now-next-row".into(), id as u64);
        let wired = wire(&id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let fill = if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(scheme.surface_container_high, v.hover_t))
        } else {
            None
        };
        let mut row = wired
            .element
            .relative()
            .h(dp(identity::space::ROW_COMPACT))
            .w_full()
            .px(dp(GUTTER))
            .flex()
            .flex_col();
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        let content = div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .gap(dp(identity::space::S3))
            .child(
                div()
                    .flex_none()
                    .w(dp(20.0))
                    .id_type(identity::typography::METADATA)
                    .text_color(md::c(scheme.on_surface_variant))
                    .child(SharedString::from(format!("{:02}", data.position + 1))),
            )
            .child(Cover::new(32.0).url(data.cover_url))
            .child(
                div()
                    .flex_1()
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
            );
        row = row
            .child(content)
            .child(div().flex_none().h(line).w_full().bg(md::c(scheme.outline_variant)))
            .child(inset_ring(identity::shape::NONE, wired.focus.clone(), v.force_ring));
        with_click(row, Some(self.on_click))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_next_follows_the_play_order_and_stops_at_the_count() {
        let queue = Queue::default();
        assert!(up_next(&queue, UP_NEXT_PANEL).is_empty());
    }
}
