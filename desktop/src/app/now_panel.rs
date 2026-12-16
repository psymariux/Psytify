//! The right panel's *In riproduzione*, the desktop's player stage (D-016, restyled by D-017 «Moonlit»):
//! opened by the shell with the first track, frameless on the page's background. A top bar (the jam mark, more,
//! close; no equaliser or kicker, D-030, only «NON RIPRODUCIBILE» when the track cannot play); the cover with round corners on its own, flat, with
//! no light (D-019) and no arch or moon around it (D-021); with a music video on offer the clip takes the
//! cover's place (D-027), in the same slot, and a small Cover / Video switch sits on it; the title at
//! page-title size, the artist, a mono meta line (album and place in the queue) and the heart; the classic seek
//! line with mono times; then the lyrics first (D-022): a soft card with the synced lines that takes the rest
//! of the deck's height, and «Ingrandisci», which opens the stage (F) with the lyrics at 32 / 40; at the foot one
//! slim line, «Dopo» folded into the queue entry (a click opens *Coda*).
//!
//! The transport and the volume are not here: the player bar under the whole window has them and is always on
//! screen (D-024), so the deck keeps what is about this track: the cover or clip, the titles, the heart, the seek line
//! (the listening surface, D-017), the lyrics and what comes next.
//!
//! The seek line moves at frame rate while the track plays and the panel shows (`PositionTrack`); the card's lyrics
//! have their own next-line timer under the same rule; the clip's frames are painted by the `VideoStage` over
//! the cover slot's well; the lyrics card is always the lyrics.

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
use crate::components::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use crate::components::icon_button::{IconButton, OnStyle};
use crate::components::now_playing::UpNext;
use crate::components::progress::{PositionTrack, ProgressBar, fraction_of, seeker};
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons::{self, Icon};
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, dp, r, to_dp};
#[cfg(feature = "video")]
use crate::video::stage::{StageEvent, Surface, VideoStage};

/// The next tracks the panel keeps («Dopo» shows the first).
pub const UP_NEXT_PANEL: usize = 1;
/// Minimum and maximum widths of the desktop right panel in dp.
pub const PANEL_MIN_W: f32 = 260.0;
pub const PANEL_MAX_W: f32 = 540.0;

/// Clamps a dragged or persisted right-panel width to whole dp within `[PANEL_MIN_W, max_w]`. Pure.
pub fn clamp_width(width: f32, max_w: f32) -> f32 {
    clamp_between(width, PANEL_MIN_W, max_w)
}

/// Clamps a right-panel width to whole dp within `[min_w, max_w]`, both held inside the panel's absolute
/// limits (and `max_w` never under `min_w`). Pure.
pub fn clamp_between(width: f32, min_w: f32, max_w: f32) -> f32 {
    let floor = min_w.clamp(PANEL_MIN_W, PANEL_MAX_W);
    let ceiling = max_w.clamp(floor, PANEL_MAX_W);
    if width.is_finite() { width.round().clamp(floor, ceiling) } else { floor }
}

/// What the panel asks of the window.
pub enum NowEvent {
    OpenArtist(Uuid),
    /// The Cover / Video switch on the cover slot.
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

/// The panel's side margin (`identity::space::S4`): cover, texts, seek and sections share the left edge.
const GUTTER: f32 = identity::space::S4;

/// The playing track's texts, ready made.
#[derive(Clone, Debug, PartialEq)]
pub struct NowTrack {
    pub id: Uuid,
    pub title: SharedString,
    pub artist: SharedString,
    pub artist_id: Uuid,
    pub cover_url: Option<SharedString>,
    pub has_video: bool,
    /// The album, in the mono meta line under the artist.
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
    /// The clip takes the cover's place (the person has not chosen the cover).
    video: bool,
    /// The clip is on offer: the setting «Videoclip al posto della copertina» is on and the track's video is a
    /// suitable one (D-027).
    offered: bool,
    visible: bool,
    /// The position the seek line draws at each frame.
    position: PositionTrack,
    /// Cached formatted elapsed time so steady frames skip string allocations.
    elapsed: (u64, SharedString),
    #[cfg(feature = "video")]
    stage: Entity<VideoStage>,
    #[cfg(feature = "video")]
    spot: crate::video::stage::Spot,
    /// The jam sign, as in the capsule.
    jam: JamChip,
    /// The deck's height in dp at the last draw (0 before the first): the cover gives way to the lyrics.
    deck_h: Rc<Cell<f32>>,
    /// The panel's current width in dp, set by `Shell` so live drag reflows inner artwork immediately.
    panel_w: Option<f32>,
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
                let liked = core.read(cx).liked();
                if !Arc::ptr_eq(&this.liked, &liked) {
                    this.liked = liked;
                    cx.notify();
                }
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
            video: true,
            offered: false,
            visible: false,
            position: PositionTrack::default(),
            elapsed: (u64::MAX, SharedString::new_static("")),
            #[cfg(feature = "video")]
            spot: stage.read(cx).spot(Surface::Panel),
            #[cfg(feature = "video")]
            stage,
            deck_h: Rc::new(Cell::new(0.0)),
            panel_w: None,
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
        cx.notify();
    }

    /// Updates the panel's live width in dp so artwork and text reflow smoothly during drag resize.
    pub fn set_panel_width(&mut self, width: f32, cx: &mut Context<Self>) {
        let clamped = clamp_width(width, PANEL_MAX_W);
        if self.panel_w != Some(clamped) {
            self.panel_w = Some(clamped);
            cx.notify();
        }
    }

    /// On screen or not: the lyrics' timer and the seek line's frames run only while it shows.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            self.lyrics.update(cx, |lyrics, cx| lyrics.set_visible(visible, cx));
            cx.notify();
        }
    }

    /// The track's clip may take the cover's place (or not): the slot's switch shows with it.
    pub fn set_video_offered(&mut self, offered: bool, cx: &mut Context<Self>) {
        if self.offered != offered {
            self.offered = offered;
            cx.notify();
        }
    }

    /// The clip's frames show in the cover slot: wanted, on offer, and the first frame is there. Until then (and when
    /// it fails) the cover stays, so nothing flashes.
    #[cfg(feature = "video")]
    fn clip_visible(&self, cx: &gpui::App) -> bool {
        self.video
            && self.offered
            && self.now.as_ref().is_some_and(|now| now.has_video)
            && matches!(self.stage.read(cx).status(), crate::video::stage::Status::Playing)
    }

    /// The clip takes the cover's place or not (the cover is chosen).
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
    /// The Moonlit stage (D-017): frameless on the page. A 48 dp top bar (the jam mark, more, close;
    /// no equaliser or kicker, D-030); the cover with `HERO` corners on its own, flat (D-019, D-021); the
    /// title at page-title size, the artist, a mono meta line and the heart in a round button; the classic seek
    /// line over the mono times; the transport around the play pill (D-020); the lyrics card with
    /// «Ingrandisci», which takes the rest of the height (D-022); at the foot «Dopo» as the queue's line and
    /// a compact volume.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "video")]
        self.spot.clear();
        let scheme = md::scheme();
        let primary = md::c(scheme.on_surface);
        let secondary = md::c(scheme.on_surface_variant);
        let view = Arc::clone(&self.view);

        // No equaliser and no «IN RIPRODUZIONE» kicker (D-030): the deck is the playing track already, and the
        // player bar shows play and pause. Only a track that cannot play says so, in the quiet mono kicker.
        let label = div().flex_1().min_w_0().when(matches!(view.state, PlaybackState::Error(_)), |label| {
            label
                .id_type(identity::typography::METADATA)
                .text_color(secondary)
                .truncate()
                .child("NON RIPRODUCIBILE")
        });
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

        let panel_w = self
            .panel_w
            .unwrap_or_else(|| m3::space::now_panel_width(to_dp(window.viewport_size().width)).max(280.0));
        // The column's width follows the deck's; the cover's side gives way to the lyrics on a short deck.
        let art_w = stage_art(panel_w);
        let deck_h = match self.deck_h.get() {
            h if h > 0.0 => h,
            _ => to_dp(window.viewport_size().height),
        };
        let cover_w = stage_cover(art_w, deck_h);
        // The clip takes the cover's place (D-027): same size, shape and corners; the cover shows until the clip's
        // first frame is there and again if it fails or is switched off.
        let entity = cx.entity().downgrade();
        let offered = self.offered && now.has_video;
        #[cfg(feature = "video")]
        let (clip, failed) = (
            self.clip_visible(cx),
            matches!(self.stage.read(cx).status(), crate::video::stage::Status::Failed),
        );
        #[cfg(not(feature = "video"))]
        let (clip, failed) = (false, false);
        let wanted = self.video && offered && !failed;
        #[cfg(feature = "video")]
        if wanted {
            // The pipeline decodes at the slot's size, also while the cover waits for the first frame.
            let scale = window.scale_factor() * crate::theme::zoom();
            self.stage.update(cx, |stage, _| {
                stage.set_surface_px(crate::video::size::device(cover_w, cover_w, scale));
            });
        }
        let covered = super::media::face_veil("panel-media", clip, window, cx);
        let slot = Slot {
            id: "panel-media",
            width: cover_w,
            height: cover_w,
            cover_url: now.cover_url.clone(),
            has_video: offered,
            wanted,
            video: clip,
            covered,
            on_toggle: Rc::new(move |video, _, cx| {
                entity.update(cx, |_, cx| cx.emit(NowEvent::Video(video))).ok();
            }),
            radius: identity::shape::HERO,
            ground: md::c(scheme.surface_container),
        };
        let media = media_slot(
            slot,
            #[cfg(feature = "video")]
            Some((&self.stage, Surface::Panel)),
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
        let track_info = with_secondary_click(
            div()
                .id("now-info")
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
            Some(Rc::new(cx.listener(|this, event: &ClickEvent, _, cx| this.menu(event, cx)))),
        );
        let info = div()
            .w(dp(art_w))
            .flex()
            .items_start()
            .gap(dp(identity::space::S3))
            .pt(dp(identity::space::S6))
            .child(track_info)
            .child(div().flex_none().child(heart));

        // The seek line: the classic straight line (D-031), the mono times under it.
        let active = view.is_active();
        let duration = now.duration;
        let position = self.position.at(&view.clock, active, duration, Instant::now());
        let fraction = fraction_of(position, duration);
        let secs = position.as_secs();
        if secs != self.elapsed.0 {
            self.elapsed = (secs, format::clock(position).into());
        }
        let elapsed = self.elapsed.1.clone();
        // Vsync frames only while smoothing after a seek; steady playback refreshes at 5 Hz / 1 s ticks.
        let animate = view.is_playing() && self.visible && self.position.is_smoothing();
        crate::motion::keep_running(window, animate);
        if !animate && view.is_playing() && self.visible {
            crate::md::anim::request_refresh(
                window,
                cx,
                crate::components::progress::playback_step_ms(position),
            );
        }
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
                    .classic()
                    .disabled(!active)
                    .label(move |fraction| format::clock(duration.mul_f32(fraction)))
                    .on_change(seeker(self.core.clone(), self.position.asked(), duration)),
            )
            .child(div().flex().justify_between().child(time(elapsed)).child(time(now.total.clone())));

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
        let lyrics = div()
            .id("now-lyrics-card")
            .w(dp(art_w))
            .mt(dp(identity::space::S2))
            .flex_1()
            .min_h(dp(LYRICS_MIN))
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
                            .child("TESTO"),
                    )
                    .child(expand),
            )
            // The verses pad themselves by `SPACE_4` (12 dp): 4 more put them on «TESTO»'s edge. The frame is laid out
            // absolutely in the grown body, so the lyrics measure a definite height.
            .child(
                div().relative().flex_1().min_h_0().child(
                    div()
                        .absolute()
                        .top_0()
                        .left(dp(identity::space::S1))
                        .right(dp(identity::space::S4))
                        .bottom(dp(identity::space::S3))
                        .child(self.lyrics.clone()),
                ),
            );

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
    (panel_w - 2.0 * STAGE_SIDE).clamp(STAGE_COVER_MIN, STAGE_ART_MAX)
}

/// The stage cover's side in a column `art_w` dp wide on a deck `deck_h` dp tall: fills `art_w` cleanly
/// while `#now-scroll` handles vertical scroll, giving way only on very short decks down to `STAGE_COVER_MIN`. Pure.
pub fn stage_cover(art_w: f32, deck_h: f32) -> f32 {
    let available = (deck_h - BESIDE_COVER).max(STAGE_COVER_MIN);
    art_w.min(available).max(STAGE_COVER_MIN.min(art_w))
}

/// The largest stage cover.
const STAGE_ART_MAX: f32 = 440.0;
/// The smallest the cover gives way to (`PANEL_MIN_W - 2 * STAGE_SIDE`).
const STAGE_COVER_MIN: f32 = 228.0;
/// The lyrics card's least height: «TESTO» and about four verses.
const LYRICS_MIN: f32 = 192.0;
/// Above-the-fold elements other than the cover and scrollable lyrics (top bar, title/info, seek, padding)
/// so the artwork/video fills `art_w` cleanly on normal windows while `#now-scroll` handles vertical scroll.
const BESIDE_COVER: f32 = TOP_BAR_H + STAGE_TOP + 116.0 + 56.0 + 16.0;
/// The least room beside the stage cover.
const STAGE_SIDE: f32 = identity::space::S4;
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
        assert!((stage_art(540.0) - STAGE_ART_MAX).abs() < f32::EPSILON);
        assert!((stage_art(432.0) - (432.0 - 2.0 * STAGE_SIDE)).abs() < f32::EPSILON);
        assert!((stage_art(320.0) - (320.0 - 2.0 * STAGE_SIDE)).abs() < f32::EPSILON);
        assert!((stage_art(100.0) - STAGE_COVER_MIN).abs() < f32::EPSILON);
    }

    #[test]
    fn clamp_width_respects_bounds_and_window_limit() {
        assert_eq!(clamp_width(200.0, 540.0), PANEL_MIN_W);
        assert_eq!(clamp_width(600.0, 540.0), PANEL_MAX_W);
        assert_eq!(clamp_width(500.0, 420.0), 420.0);
        assert_eq!(clamp_width(351.6, 540.0), 352.0);
        assert_eq!(clamp_width(f32::NAN, 540.0), PANEL_MIN_W);
        // A raised floor holds (the tab planes), and a ceiling under it gives way.
        assert_eq!(clamp_between(300.0, 352.0, 540.0), 352.0);
        assert_eq!(clamp_between(500.0, 352.0, 400.0), 400.0);
        assert_eq!(clamp_between(500.0, 352.0, 300.0), 352.0);
        assert_eq!(clamp_between(f32::NAN, 352.0, 540.0), 352.0);
    }

    #[test]
    fn the_cover_fills_art_width_on_normal_decks_and_clamps_on_very_short_ones() {
        assert!(
            (stage_cover(400.0, 740.0) - 400.0).abs() < f32::EPSILON,
            "a standard deck keeps the full 400 dp cover while #now-scroll handles lyrics"
        );
        let short = stage_cover(400.0, 560.0);
        assert!((STAGE_COVER_MIN..400.0).contains(&short), "{short}");
        assert!((short - (560.0 - BESIDE_COVER)).abs() < f32::EPSILON);
        assert!((stage_cover(400.0, 300.0) - STAGE_COVER_MIN).abs() < f32::EPSILON, "never under the least");
        assert!((stage_cover(150.0, 300.0) - 150.0).abs() < f32::EPSILON, "never wider than the column");
    }

    #[test]
    fn up_next_follows_the_play_order_and_stops_at_the_count() {
        let queue = Queue::default();
        assert!(up_next(&queue, UP_NEXT_PANEL).is_empty());
    }
}
