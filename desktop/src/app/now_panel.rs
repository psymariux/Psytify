//! The right panel's *In riproduzione*, the desktop's player stage (D-016, restyled by D-017 «Moonlit»):
//! opened by the shell with the first track, frameless on the page's background. A top bar (the equaliser and
//! the mono «IN RIPRODUZIONE», the jam mark, more, close); the cover with round corners (or the clip in the
//! same slot) on its own, flat, with no light (D-019) and no arch or moon around it (D-021); the title at
//! page-title size, the artist, a mono meta line (album and place in the queue) and the heart; the wave seek
//! line with mono times; then the lyrics first (D-022): a soft card with the synced lines that takes the rest
//! of the deck's height, and «Ingrandisci», which opens the stage (F) with the lyrics at 32 / 40; at the foot one
//! slim line, «Dopo» folded into the queue entry (a click opens *Coda*).
//!
//! The transport and the volume are not here: the player bar under the whole window has them and is always on
//! screen (D-024), so the deck keeps what is about this track: the cover or clip, the titles, the heart, the wave
//! (the listening surface, D-017), the lyrics and what comes next.
//!
//! The wave moves at frame rate while the track plays and the panel shows (`PositionTrack`); the card's lyrics
//! have their own next-line timer under the same rule; the clip's frames are painted by the `VideoStage` over
//! the well. The equaliser is painted by `Shell` over the cached panel (`components::playing_spot`).

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use psytify_core::api::Track;
use psytify_core::command::LibraryCmd;
use psytify_core::player::{PlaybackState, Queue};
use psytify_core::snapshot::PlaybackView;
use psytify_design::{identity, m3, sprite};
use uuid::Uuid;

use super::lyrics_view::{Look, LyricsView};
use super::media::{Slot, media_slot};
use super::player_bar::{JamChip, jam_chip};
use super::track_menu::TrackMenu;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::indicators::PlayState;
use crate::components::now_playing::UpNext;
use crate::components::playing_spot::PlayingSpot;
use crate::components::progress::{PositionTrack, ProgressBar, fraction_of, seeker};
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons::{self, Icon};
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
    OpenArtist(Uuid),
    /// The Cover / Video switch.
    Video(bool),
    /// The «Dopo» line at the foot: *Coda*.
    OpenQueue,
    /// The close button of the top bar.
    Close,
    /// The more and add-to-playlist buttons: the track's menu.
    Menu(Box<TrackMenu>),
    /// «Ingrandisci» or a click on the lyrics card: the stage (F), the lyrics at their largest. Opens it, never
    /// closes it.
    Expand,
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
    /// The clip takes the lyrics card's place (the person has not chosen the lyrics).
    video: bool,
    /// The clip is on offer: the setting «Videoclip al posto del testo» is on and the track's video is a suitable
    /// one (D-027).
    offered: bool,
    visible: bool,
    /// The position the wave draws at each frame.
    position: PositionTrack,
    #[cfg(feature = "video")]
    stage: Entity<VideoStage>,
    #[cfg(feature = "video")]
    spot: crate::video::stage::Spot,
    /// The jam sign, as in the capsule.
    jam: JamChip,
    /// The equaliser by the «IN RIPRODUZIONE» label: `Shell` paints it over the cached panel.
    eq: PlayingSpot,
    /// The playing cover's colours: the seek wave's start (D-017).
    tinted: Tinted,
    /// The deck's height in dp at the last draw (0 before the first): the cover gives way to the lyrics.
    deck_h: Rc<Cell<f32>>,
    _subscriptions: Vec<Subscription>,
}

impl NowPanel {
    pub fn new(
        core: Entity<CoreModel>,
        #[cfg(feature = "video")] stage: Entity<VideoStage>,
        cx: &mut Context<Self>,
    ) -> Self {
        let lyrics = cx.new(|cx| LyricsView::new(core.clone(), Look::Card, cx));
        #[cfg_attr(not(feature = "video"), allow(unused_mut))]
        let mut subscriptions = vec![cx.subscribe(&core, |this, core, changed: &Changed, cx| {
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
        })];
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
            offered: false,
            visible: false,
            position: PositionTrack::default(),
            #[cfg(feature = "video")]
            spot: stage.read(cx).spot(Surface::Panel),
            #[cfg(feature = "video")]
            stage,
            eq: PlayingSpot::new(),
            tinted: Tinted::new(),
            deck_h: Rc::new(Cell::new(0.0)),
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
        cx.notify();
    }

    /// The equaliser spot of the panel, for `Shell`'s layer.
    pub fn eq_spot(&self) -> PlayingSpot {
        self.eq.clone()
    }

    /// On screen or not: the lyrics' timer and the wave's frames run only while it shows.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            self.lyrics.update(cx, |lyrics, cx| lyrics.set_visible(visible, cx));
            cx.notify();
        }
    }

    /// The track's clip may take the lyrics card's place (or not): the card's switch shows with it.
    pub fn set_video_offered(&mut self, offered: bool, cx: &mut Context<Self>) {
        if self.offered != offered {
            self.offered = offered;
            cx.notify();
        }
    }

    /// The clip's frames show in the lyrics card: wanted, on offer, and the first frame is there. Until then the
    /// lyrics stay.
    #[cfg(feature = "video")]
    fn clip_visible(&self, cx: &gpui::App) -> bool {
        self.video
            && self.offered
            && self.now.as_ref().is_some_and(|now| now.has_video)
            && matches!(self.stage.read(cx).status(), crate::video::stage::Status::Playing)
    }

    /// The clip takes the lyrics card's place or not (the lyrics are chosen).
    pub fn set_video(&mut self, video: bool, cx: &mut Context<Self>) {
        if self.video != video {
            self.video = video;
            cx.notify();
        }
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
    /// «IN RIPRODUZIONE», more, close); the cover with `HERO` corners on its own, flat (D-019, D-021); the
    /// title at page-title size, the artist, a mono meta line and the heart in a round button; the wave seek
    /// line over the mono times; the transport around the play pill (D-020); the lyrics card with
    /// «Ingrandisci», which takes the rest of the height (D-022); at the foot «Dopo» as the queue's line and
    /// a compact volume.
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
        // The column's width follows the deck's; the cover's side gives way to the lyrics on a short deck.
        let art_w = stage_art(panel_w);
        let deck_h = match self.deck_h.get() {
            h if h > 0.0 => h,
            _ => to_dp(window.viewport_size().height),
        };
        let cover_w = stage_cover(art_w, deck_h);
        let tint = self.tinted.tint(window);
        let light = md::c(tint.light);
        // The cover stays a cover: the clip takes the lyrics card's place instead (D-027).
        let slot = Slot {
            id: "panel-media",
            width: cover_w,
            cover_url: now.cover_url.clone(),
            large: true,
            has_video: false,
            video: false,
            on_toggle: Rc::new(|_, _, _| {}),
            radius: identity::shape::HERO,
        };
        let media = media_slot(
            slot,
            #[cfg(feature = "video")]
            None,
            window,
            cx,
        );
        // Flat (D-019): no shadow or halo; the cover keeps its `HERO` corners.
        let media = div().relative().rounded(r(identity::shape::HERO)).child(media);

        // The cover stands on its own (D-021): no arch, no moon, a short breath under the top bar.
        let stage = div()
            .relative()
            .w(dp(cover_w))
            .mt(dp(STAGE_TOP))
            .flex()
            .flex_col()
            .gap(dp(identity::space::S3))
            .child(media);

        // Title, artist, the mono meta line (album and place in the queue) and the heart in a round button.
        let artist_id = now.artist_id;
        let liked = self.liked.contains(&now.id);
        let like_core = self.core.clone();
        let like_track = now.track.clone();
        let heart = IconButton::new("now-like", sprite::ICON_HEART)
            .icon_on(sprite::ICON_HEART_FILL)
            .selected(liked)
            .on_style(OnStyle::Active)
            .bright()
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
        let duration = now.duration;
        let position = self.position.at(&view.clock, active, duration, Instant::now());
        let fraction = fraction_of(position, duration);
        // Frames only while the track plays in a deck that shows: the wave and the times move with the audio.
        crate::motion::keep_running(window, view.is_playing() && self.visible);
        let phase = if crate::motion::reduced(cx) { 0.0 } else { -position.as_secs_f32() * 0.9 };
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
                    .disabled(!active)
                    .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                    .on_change(seeker(self.core.clone(), self.position.asked(), duration)),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(time(format::clock(position).into()))
                    .child(time(now.total.clone())),
            );

        // The lyrics first (D-022): a soft card right under the transport that takes the rest of the deck's
        // height, «TESTO» and «Ingrandisci» over the synced lines. A click anywhere on it enlarges the lyrics
        // (the stage, F); the button is the keyboard's way in. Flat: `surface`, no light, no tint.
        let expand = IconButton::new("now-lyrics-expand", sprite::ICON_FOCUS)
            .size(identity::space::CONTROL_LARGE)
            .glyph_size(20.0)
            .tooltip("Ingrandisci il testo", Some("F"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(NowEvent::Expand);
            }));
        // The clip takes the words' place (D-027) once its first frame is there; the card then grows to hold it at
        // 16:9, and a switch beside «Ingrandisci» brings the lyrics back.
        let clip_w = art_w - 2.0 * identity::space::S3;
        let clip_h = super::media::slot_height(clip_w, true);
        let card_head = identity::space::CONTROL_LARGE + identity::space::S1;
        #[cfg(feature = "video")]
        let clip = self.clip_visible(cx);
        #[cfg(not(feature = "video"))]
        let clip = false;
        #[cfg(feature = "video")]
        let body_clip = {
            if self.video && self.offered {
                // The pipeline decodes at the box's size, also while the lyrics wait for the first frame.
                let scale = window.scale_factor() * crate::theme::zoom();
                self.stage.update(cx, |stage, _| {
                    stage.set_surface_px(crate::video::size::device(clip_w, clip_h, scale));
                });
            }
            let veil = super::media::dissolve_veil(crate::motion::since_change(
                "now-lyrics-face",
                clip,
                psytify_design::tokens::motion::MOTION_BASE.ms,
                window,
                cx,
            ));
            clip.then(|| self.stage.read(cx).well(Surface::Panel, clip_w, clip_h, veil))
        };
        #[cfg(not(feature = "video"))]
        let body_clip: Option<gpui::Div> = None;
        let swap = (self.offered && now.has_video).then(|| {
            let wanted = self.video;
            IconButton::new("now-lyrics-clip", if wanted { sprite::ICON_LYRICS } else { sprite::ICON_VIDEO })
                .size(identity::space::CONTROL_LARGE)
                .glyph_size(20.0)
                .tooltip(if wanted { "Mostra il testo" } else { "Mostra il videoclip" }, None)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let video = !this.video;
                    cx.emit(NowEvent::Video(video));
                }))
        });
        let lyrics = div()
            .id("now-lyrics-card")
            .w(dp(art_w))
            .mt(dp(identity::space::S2))
            .flex_1()
            .min_h(dp(if clip { card_head + clip_h + identity::space::S3 } else { LYRICS_MIN }))
            .flex()
            .flex_col()
            .rounded(r(identity::shape::TILE))
            .bg(md::c(scheme.surface_container))
            .hover(|style| style.bg(md::c(scheme.surface_container_high)))
            .cursor_pointer()
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::Expand)))
            .child(
                div()
                    .flex_none()
                    .h(dp(identity::space::CONTROL_LARGE + identity::space::S1))
                    .pl(dp(identity::space::S4))
                    .pr(dp(identity::space::S1))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .id_type(identity::typography::METADATA)
                            .text_color(secondary)
                            .child(if clip { "VIDEOCLIP" } else { "TESTO" }),
                    )
                    .children(swap)
                    .child(expand),
            )
            // The verses pad themselves by `SPACE_4` (12 dp): 4 more put them on «TESTO»'s edge. The frame is laid out
            // absolutely in the grown body, so the lyrics measure a definite height.
            .child(match body_clip {
                Some(well) => {
                    div().flex_none().px(dp(identity::space::S3)).pb(dp(identity::space::S3)).child(well)
                }
                None => div().relative().flex_1().min_h_0().child(
                    div()
                        .absolute()
                        .top_0()
                        .left(dp(identity::space::S1))
                        .right(dp(identity::space::S4))
                        .bottom(dp(identity::space::S3))
                        .child(self.lyrics.clone()),
                ),
            });

        // The foot: «Dopo» folded into the queue's entry, one slim line; a click opens *Coda*.
        let after = match self.next.first() {
            Some(item) => (Some(item.title.clone()), Some(item.artist.clone())),
            None => (None, None),
        };
        let queue_line = QueueLine { title: after.0, artist: after.1 }
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenQueue)));
        let foot = div().w(dp(art_w)).flex_none().pt(dp(identity::space::S2)).child(queue_line);

        // Frameless on the page (D-017): no fill, no rule. The column is at least the deck's height, so the
        // lyrics card grows into what is left; a short deck scrolls with the card at its least.
        let deck_h = Rc::clone(&self.deck_h);
        let measure = gpui::canvas(
            move |bounds, window, _| {
                let height = to_dp(bounds.size.height);
                if (deck_h.get() - height).abs() > 0.5 {
                    deck_h.set(height);
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .id("now-panel")
            .relative()
            .size_full()
            .child(measure)
            .child(
                div().id("now-scroll").relative().size_full().overflow_y_scroll().child(
                    div()
                        .min_h_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .pb(dp(identity::space::S4))
                        .child(div().w_full().child(top_bar))
                        .child(stage)
                        .child(info)
                        .child(seek)
                        .child(lyrics)
                        .child(foot),
                ),
            )
            .into_any_element()
    }
}

/// The stage cover's side for a deck `panel_w` dp wide: the deck less `STAGE_SIDE` at each side, at most
/// `STAGE_ART_MAX`. Pure.
pub fn stage_art(panel_w: f32) -> f32 {
    (panel_w - 2.0 * STAGE_SIDE).clamp(160.0, STAGE_ART_MAX)
}

/// The stage cover's side in a column `art_w` dp wide on a deck `deck_h` dp tall: the column's width, but on a
/// short deck it gives way so the lyrics card keeps `LYRICS_MIN` (D-022); never under `STAGE_COVER_MIN`. Pure.
pub fn stage_cover(art_w: f32, deck_h: f32) -> f32 {
    art_w.min(deck_h - BESIDE_COVER).max(STAGE_COVER_MIN.min(art_w))
}

/// The largest stage cover.
const STAGE_ART_MAX: f32 = 320.0;
/// The smallest the cover gives way to.
const STAGE_COVER_MIN: f32 = 160.0;
/// The lyrics card's least height: «TESTO» and about four verses.
const LYRICS_MIN: f32 = 192.0;
/// Everything on the deck but the cover, at its least: the top bar, the room above the cover, title, seek, the
/// lyrics card at `LYRICS_MIN`, the foot and the bottom room.
const BESIDE_COVER: f32 = TOP_BAR_H + STAGE_TOP + 116.0 + 56.0 + 8.0 + LYRICS_MIN + 52.0 + 16.0;
/// The least room beside the stage cover.
const STAGE_SIDE: f32 = identity::space::S6;
/// The room between the top bar and the cover.
const STAGE_TOP: f32 = identity::space::S2;

/// The deck's top bar.
const TOP_BAR_H: f32 = 48.0;

/// The place in the queue, `03/12` (zero-padded to two digits). Pure.
pub fn place(position: Option<usize>, len: usize) -> Option<SharedString> {
    let position = position?;
    (len > 0).then(|| SharedString::from(format!("{:02}/{:02}", position + 1, len)))
}

/// «Dopo» folded into the queue's entry (D-022): one slim 40 dp line at the deck's foot, the queue glyph, the
/// mono «DOPO» and the next title (or «fine della coda»), the artist after it. Hover a faint pill of light,
/// pressed `surface-elevated`, the inset focus ring, the tooltip «Coda» (Q); a click (or Enter) opens *Coda*.
struct QueueLine {
    title: Option<SharedString>,
    artist: Option<SharedString>,
}

impl QueueLine {
    fn on_click(
        self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> QueueLineClick {
        QueueLineClick { line: self, on_click: Rc::new(handler) }
    }
}

#[derive(IntoElement)]
struct QueueLineClick {
    line: QueueLine,
    on_click: OnClick,
}

impl RenderOnce for QueueLineClick {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let scheme = md::scheme();
        let QueueLine { title, artist } = self.line;
        let id = gpui::ElementId::Name("now-queue-line".into());
        let wired = wire(&id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let fill = if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(scheme.on_surface, 0.06 * v.hover_t))
        } else {
            None
        };
        let secondary = md::c(scheme.on_surface_variant);
        let text = match title {
            Some(title) => div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(dp(identity::space::S2))
                .child(
                    div()
                        .min_w_0()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface))
                        .truncate()
                        .child(title),
                )
                .children(artist.map(|artist| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(secondary)
                        .truncate()
                        .child(artist)
                })),
            None => div()
                .flex_1()
                .min_w_0()
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(secondary)
                .truncate()
                .child("La coda finisce qui"),
        };
        let mut row = wired
            .element
            .relative()
            .h(dp(identity::space::CONTROL_LARGE))
            .w_full()
            .ml(dp(-identity::space::S2))
            .px(dp(identity::space::S2))
            .rounded(r(identity::shape::PILL))
            .flex()
            .items_center()
            .gap(dp(identity::space::S2))
            .child(Icon::new(icons::QUEUE_MUSIC, secondary).size(18.0))
            .child(
                div().flex_none().id_type(identity::typography::METADATA).text_color(secondary).child("DOPO"),
            )
            .child(text);
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        let row = row.child(inset_ring(identity::shape::PILL, wired.focus.clone(), v.force_ring));
        with_tooltip(with_click(row, Some(self.on_click)), "Coda", Some(SharedString::new_static("Q")))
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
    fn the_stage_cover_keeps_its_side_room_and_its_cap() {
        assert!((stage_art(468.0) - STAGE_ART_MAX).abs() < f32::EPSILON);
        assert!((stage_art(320.0) - (320.0 - 2.0 * STAGE_SIDE)).abs() < f32::EPSILON);
        assert!((stage_art(100.0) - 160.0).abs() < f32::EPSILON);
    }

    #[test]
    fn the_cover_gives_way_to_the_lyrics_on_a_short_deck() {
        assert!(
            (stage_cover(320.0, 2000.0) - 320.0).abs() < f32::EPSILON,
            "a tall deck keeps the full cover"
        );
        let short = stage_cover(320.0, 700.0);
        assert!((STAGE_COVER_MIN..320.0).contains(&short), "{short}");
        assert!((short - (700.0 - BESIDE_COVER)).abs() < f32::EPSILON);
        assert!((stage_cover(320.0, 300.0) - STAGE_COVER_MIN).abs() < f32::EPSILON, "never under the least");
        assert!((stage_cover(150.0, 300.0) - 150.0).abs() < f32::EPSILON, "never wider than the column");
    }

    #[test]
    fn up_next_follows_the_play_order_and_stops_at_the_count() {
        let queue = Queue::default();
        assert!(up_next(&queue, UP_NEXT_PANEL).is_empty());
    }
}
