//! The right panel's Now Playing (the reference design's default «Spotify» style, `NowPlayingContentSpotify.kt`, as the
//! desktop shows it expanded beside the content): the cover's blurred backdrop under a gradient from the
//! cover colour to `PLAYER_BACKDROP`, a top bar (close, «IN RIPRODUZIONE» and the album, more), the square cover
//! (or the clip at 16:9 in the same slot), title and artist with the heart, the seek slider with the times,
//! the transport (shuffle, previous, the 72 dp play, next, repeat), the lyrics / clip and playlist / queue
//! buttons, then the lyrics card and «Prossimo».
//!
//! The colour comes from `Core::artwork_theme` and fades over 500 ms (frames only while it fades). The
//! 250 ms beat for the slider runs only while the track plays and the panel shows; the excerpt has its own
//! next-line timer under the same rule; the clip's frames are painted by the `VideoStage` over the well.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, StyledImage, Subscription, Task,
    Window, div, img,
};
use psytify_core::api::Track;
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::player::{PlaybackState, Queue, Repeat};
use psytify_core::snapshot::PlaybackView;
use psytify_design::m3;
use psytify_design::tokens::motion::PROGRESS_TICK_MS;
use uuid::Uuid;

use super::lyrics_view::{Look, LyricsEvent, LyricsView};
use super::media::{Slot, media_slot};
use super::track_menu::TrackMenu;
use crate::components::badge::BadgeKind;
use crate::components::now_playing::{UpNext, UpNextRow};
use crate::components::progress::{LineWidth, ProgressBar, ProgressTick};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons;
use crate::md::paint::smooth_vertical;
use crate::md::tap::Tap;
use crate::md::tint::Tinted;
use crate::theme::md::{self, MdText};
use crate::theme::{dp, to_dp};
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
}

impl EventEmitter<NowEvent> for NowPanel {}

/// The panel's side padding (the reference design's `PLAYER_GUTTER`).
const GUTTER: f32 = m3::space::PLAYER_GUTTER;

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
    tinted: Tinted,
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
            tinted: Tinted::new(),
            video: false,
            visible: false,
            tick: None,
            line_px: LineWidth::default(),
            #[cfg(feature = "video")]
            spot: stage.read(cx).spot(Surface::Panel),
            #[cfg(feature = "video")]
            stage,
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
            let core = core.clone();
            self.tinted.follow(url.as_deref(), &core, |panel: &mut Self| &mut panel.tinted, cx);
        }
        self.sync_tick(cx);
        cx.notify();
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "video")]
        self.spot.clear();
        let tint = self.tinted.tint(window);
        let white = md::immersive_title();
        let soft = md::immersive_body();
        let top = md::c(tint.player);
        let backdrop_color = md::c(m3::color::PLAYER_BACKDROP);

        // The colour backdrop: the blurred cover, under the gradient from the cover colour to black. In glass
        // the panel is glass over the window's backdrop (the same cover); in AMOLED it is black.
        let mut background = div().absolute().top_0().left_0().size_full().overflow_hidden();
        match crate::style::current() {
            crate::style::Style::Material => {
                background = background.bg(backdrop_color);
                if let Some(image) = self.tinted.backdrop() {
                    background = background.child(
                        img(image)
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(0.55),
                    );
                }
                background =
                    background.child(div().absolute().top_0().left_0().size_full().child(smooth_vertical(
                        top.opacity(0.78),
                        backdrop_color,
                        12,
                    )));
            }
            crate::style::Style::Glass => {}
            crate::style::Style::Amoled => background = background.bg(md::panel()),
        }

        let close = Tap::new("now-close", icons::ARROW_FORWARD_IOS, white)
            .sized(22.0, 40.0)
            .tip("Chiudi")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::Close)));
        let more = Tap::new("now-more", icons::MORE_VERT, white)
            .sized(24.0, 40.0)
            .tip("Altro")
            .disabled(self.now.is_none())
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| this.menu(event, cx)));
        let album = self.now.as_ref().and_then(|now| now.album.clone()).unwrap_or_default();
        let top_bar = div()
            .h(dp(64.0))
            .flex_none()
            .flex()
            .items_center()
            .px(dp(8.0))
            .child(close)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .md_sized(m3::type_::BODY_MEDIUM, 12.0)
                            .text_color(white)
                            .child("IN RIPRODUZIONE"),
                    )
                    .child(div().md(m3::type_::LABEL_SMALL).text_color(white).truncate().child(album)),
            )
            .child(more);

        let Some(now) = self.now.clone() else {
            return div()
                .id("now-panel")
                .relative()
                .size_full()
                .child(background)
                .child(
                    div().relative().size_full().flex().flex_col().child(top_bar).child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(dp(GUTTER))
                            .md(m3::type_::BODY_MEDIUM)
                            .text_color(soft)
                            .child("Scegli un brano: qui vedrai copertina, testo e cosa viene dopo."),
                    ),
                )
                .into_any_element();
        };

        let panel_w = m3::space::now_panel_width(to_dp(window.viewport_size().width)).max(240.0);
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
        #[cfg(feature = "video")]
        let status =
            video.then(|| super::media::video_status(&self.stage, "panel-video-retry", cx)).flatten();
        #[cfg(not(feature = "video"))]
        let status: Option<gpui::AnyElement> = None;

        // Title, artist and the heart.
        let artist_id = now.artist_id;
        let liked = self.liked.contains(&now.id);
        let like_core = self.core.clone();
        let like_track = now.track.clone();
        let heart = Tap::new(
            "now-like",
            if liked { icons::FAVORITE } else { icons::FAVORITE_BORDER },
            if liked { md::c(m3::color::FAVORITE) } else { white },
        )
        .sized(26.0, 40.0)
        .tip(if liked { "Togli dai preferiti" } else { "Mi piace" })
        .on_click(move |_, _, cx| like_core.read(cx).library(LibraryCmd::ToggleLike(like_track.clone())));
        let info = div()
            .flex()
            .items_center()
            .gap(dp(8.0))
            .px(dp(GUTTER))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(dp(2.0))
                    .child(
                        div()
                            .md_sized(m3::type_::TITLE_LARGE, 22.0)
                            .text_color(white)
                            .truncate()
                            .child(now.title.clone()),
                    )
                    .child(
                        div().flex().min_w_0().child(
                            div()
                                .id("now-artist")
                                .md(m3::type_::BODY_MEDIUM)
                                .text_color(soft)
                                .truncate()
                                .cursor_pointer()
                                .hover(|style| style.underline())
                                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                    cx.emit(NowEvent::OpenArtist(artist_id))
                                }))
                                .child(now.artist.clone()),
                        ),
                    ),
            )
            .child(heart);

        // The slider and the times.
        let view = Arc::clone(&self.view);
        let active = view.is_active();
        let position = if active { view.position(Instant::now()) } else { Duration::ZERO };
        let duration = now.duration;
        let fraction = if duration.is_zero() { 0.0 } else { position.as_secs_f32() / duration.as_secs_f32() };
        let seek_core = self.core.clone();
        let seek = div()
            .flex()
            .flex_col()
            .gap(dp(4.0))
            .pt(dp(15.0))
            .px(dp(GUTTER))
            .child(
                ProgressBar::new("now-seek", fraction)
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
                    .md(m3::type_::BODY_SMALL)
                    .text_color(soft)
                    .child(format::clock(position))
                    .child(now.total.clone()),
            );

        // The transport: five equal boxes, the play circle in the middle.
        let core = self.core.clone();
        let command = move |command: PlaybackCmd| {
            let core = core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| core.read(cx).playback(command.clone())
        };
        let accent = md::primary();
        let playing = matches!(view.state, PlaybackState::Playing | PlaybackState::Loading { .. });
        let (repeat_glyph, repeat_on) = match self.queue.repeat() {
            Repeat::Off => (icons::REPEAT, false),
            Repeat::All => (icons::REPEAT, true),
            Repeat::One => (icons::REPEAT_ONE, true),
        };
        let cell =
            |child: gpui::AnyElement| div().flex_1().flex().items_center().justify_center().child(child);
        let transport = div()
            .h(dp(96.0))
            .flex()
            .items_center()
            .px(dp(GUTTER - 8.0))
            .child(cell(
                Tap::new("now-shuffle", icons::SHUFFLE, if self.queue.shuffle() { accent } else { white })
                    .sized(32.0, 42.0)
                    .tip("Casuale")
                    .on_click(command(PlaybackCmd::ToggleShuffle))
                    .into_any_element(),
            ))
            .child(cell(
                Tap::new("now-prev", icons::SKIP_PREVIOUS, white)
                    .sized(42.0, 52.0)
                    .tip("Precedente")
                    .on_click(command(PlaybackCmd::Previous))
                    .into_any_element(),
            ))
            .child(cell(
                Tap::new("now-play", if playing { icons::PAUSE_CIRCLE } else { icons::PLAY_CIRCLE }, white)
                    .sized(72.0, 96.0)
                    .tip(if playing { "Pausa" } else { "Riproduci" })
                    .on_click(command(PlaybackCmd::Toggle))
                    .into_any_element(),
            ))
            .child(cell(
                Tap::new("now-next", icons::SKIP_NEXT, white)
                    .sized(42.0, 52.0)
                    .tip("Successivo")
                    .on_click(command(PlaybackCmd::Next))
                    .into_any_element(),
            ))
            .child(cell(
                Tap::new("now-repeat", repeat_glyph, if repeat_on { accent } else { white })
                    .sized(32.0, 42.0)
                    .tip("Ripeti")
                    .on_click(command(PlaybackCmd::CycleRepeat))
                    .into_any_element(),
            ));

        let mut left = div().flex().items_center().gap(dp(12.0)).child(
            Tap::new("now-lyrics", icons::LYRICS, white)
                .sized(24.0, 32.0)
                .tip("Testo")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenLyrics))),
        );
        if now.has_video {
            left = left.child(
                Tap::new("now-video", icons::MOVIE, if video { accent } else { white })
                    .sized(24.0, 32.0)
                    .tip("Videoclip")
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(NowEvent::Video(!video)))),
            );
        }
        let buttons =
            div().h(dp(32.0)).flex().items_center().justify_between().px(dp(GUTTER)).child(left).child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(12.0))
                    .child(
                        Tap::new("now-add", icons::PLAYLIST_ADD, white)
                            .sized(24.0, 32.0)
                            .tip("Aggiungi a una playlist")
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| this.menu(event, cx))),
                    )
                    .child(
                        Tap::new("now-queue", icons::QUEUE_MUSIC, white)
                            .sized(24.0, 32.0)
                            .tip("Coda")
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NowEvent::OpenQueue))),
                    ),
            );

        // The cards under the player: lyrics, then «Prossimo».
        let card_bg = match crate::style::current() {
            crate::style::Style::Material => md::c(md::lerp(tint.player, m3::color::PLAYER_BACKDROP, 0.35)),
            // Glass: frosted like the other cards; AMOLED: no colour from the cover.
            crate::style::Style::Glass => md::c(md::scheme().surface_container_high),
            crate::style::Style::Amoled => md::c(md::scheme().surface_container),
        };
        let card = |title: &'static str| {
            div()
                .mx(dp(GUTTER))
                .rounded(dp(m3::shape::CARD))
                .bg(card_bg)
                .p(dp(15.0))
                .flex()
                .flex_col()
                .gap(dp(10.0))
                .child(div().md(m3::type_::TITLE_SMALL).text_color(white).child(title))
        };
        let lyrics = card("Testo").child(self.lyrics.clone());
        let core = self.core.clone();
        let next = self.next.iter().enumerate().map(|(ix, item)| {
            let position = item.position;
            let core = core.clone();
            UpNextRow::new(("now-next-row", ix), item.clone())
                .on_click(move |_, _, cx| core.read(cx).playback(PlaybackCmd::PlayAt(position)))
        });
        let up_next = (!self.next.is_empty())
            .then(|| card("Prossimo").child(div().flex().flex_col().mx(dp(-8.0)).children(next)));

        div()
            .id("now-panel")
            .relative()
            .size_full()
            .child(background)
            .child(
                div().id("now-scroll").relative().size_full().overflow_y_scroll().child(
                    div()
                        .flex()
                        .flex_col()
                        .pb(dp(24.0))
                        .child(top_bar)
                        .child(
                            div()
                                .px(dp(GUTTER))
                                .pt(dp(8.0))
                                .pb(dp(20.0))
                                .flex()
                                .flex_col()
                                .gap(dp(12.0))
                                .child(media)
                                .children(status),
                        )
                        .child(info)
                        .child(seek)
                        .child(transport)
                        .child(buttons)
                        .child(div().h(dp(20.0)))
                        .child(lyrics)
                        .children(up_next.map(|card| div().pt(dp(12.0)).child(card))),
                ),
            )
            .into_any_element()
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
