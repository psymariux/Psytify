//! «Psytify DJ» (`Page::Dj`, Expressive intensity): interactive AI radio host with a
//! native GPUI `canvas`-painted concentric DJ Orb (pulsing smoothly in `accent-warm` + subtle
//! cover-derived light while `Speaking` or `Playing`, calm when `Idle`, static under
//! `reduce_motion`), live Italian DJ commentary card, Vibe & Voice selectors, Voice Mute toggle,
//! «Nuovo set», and the «In questo set» tracklist with click-to-jump and «Salva set come Playlist».

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, EventEmitter, Hsla, InteractiveElement,
    IntoElement, ParentElement, PathBuilder, Pixels, Render, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, canvas, div, fill, point, px, size,
};
use psytify_core::command::{Command, DjCmd, DjVibe, DjVoice, LibraryCmd, PlaybackCmd};
use psytify_core::snapshot::{DjPhase, DjView, DownloadsView, PlaybackView};
use psytify_design::identity;
use psytify_design::identity::space::{S2, S3, S4, S5, S6};
use psytify_design::identity::typography::{BODY, METADATA, NUMERIC, PAGE_TITLE, SECTION_TITLE};
use psytify_design::sprite;
use uuid::Uuid;

use super::PageEvent;
use super::page_frame::PageFrame;
use super::track_list::{RowText, download_command, download_state, now_playing, plays, with_links};
use super::track_menu::TrackMenu;
use crate::components::badge::{Badge, BadgeKind, live_kicker};
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::frame::Frame;
use crate::components::icon_button::IconButton;
use crate::components::indicators::PlayState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::tile::Cover;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::md::anim::{MotionClock, request_refresh};
use crate::md::chip::Chip;
use crate::md::icons::{self, Icon};
use crate::md::tint::Tinted;
use crate::notices::Notice;
use crate::theme::{IdText, dp, md, r};

/// Refresh cadence (ms) for the animated DJ Orb when active.
const ORB_STEP_MS: u64 = 33;
/// Minimum width (dp) before switching the hero orb + caption from stacked to side-by-side.
const HERO_SPLIT_MIN: f32 = 720.0;

/// Returns `(kicker_label, is_live)` for the current DJ phase. Pure.
pub fn phase_status(phase: DjPhase) -> (&'static str, bool) {
    match phase {
        DjPhase::Idle => ("DJ IN PAUSA", false),
        DjPhase::Preparing => ("PREPARAZIONE SET", true),
        DjPhase::Speaking => ("DJ IN ONDA", true),
        DjPhase::Playing => ("IN RIPRODUZIONE", true),
    }
}

/// Computes normalized concentric ring radii (`0.0..=1.0` of half-canvas) for the DJ Orb.
/// `ms = None` means reduced motion or inactive: calm static geometry. Pure.
pub fn orb_rings(phase: DjPhase, playing: bool, ms: Option<u64>) -> [(f32, f32); 4] {
    let base = [(0.52, 0.72), (0.68, 0.48), (0.83, 0.28), (0.96, 0.14)];
    let Some(ms) = ms else {
        return base;
    };
    let t = ms as f32 / 1000.0;
    let (amp, speed) = match phase {
        DjPhase::Speaking => (0.075, 4.6),
        DjPhase::Preparing => (0.045, 3.0),
        DjPhase::Playing if playing => (0.032, 2.2),
        DjPhase::Playing | DjPhase::Idle => return base,
    };
    let mut out = base;
    for (ix, (radius, alpha)) in out.iter_mut().enumerate() {
        let phase_shift = ix as f32 * 0.95;
        let wave = (t * speed - phase_shift).sin();
        *radius = (*radius + amp * wave).clamp(0.42, 0.99);
        *alpha = (*alpha + 0.12 * wave).clamp(0.08, 0.88);
    }
    out
}

/// Formats the playlist name when saving the active DJ set. Pure.
pub fn set_playlist_name(dj: &DjView) -> String {
    let set_num = dj.set_number.max(1);
    format!("Psytify DJ · {} #{set_num}", dj.effective_vibe.label())
}

/// Side of the DJ Orb box for the available content width. Pure.
pub fn dj_orb_size(inner: f32) -> f32 {
    if inner >= 920.0 { 228.0 } else { 192.0 }
}

pub struct DjPage {
    core: Entity<CoreModel>,
    dj: Arc<DjView>,
    playback: Arc<PlaybackView>,
    downloads: Arc<DownloadsView>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    texts: Vec<RowText>,
    tinted: Tinted,
    frame: PageFrame,
    spot: PlayingSpot,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for DjPage {}

impl DjPage {
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let dj = Arc::clone(&snapshot.dj);
        let texts = dj.set_tracks.iter().map(RowText::of).collect();
        let mut page = Self {
            now: now_playing(&snapshot.playback),
            playback: Arc::clone(&snapshot.playback),
            downloads: Arc::clone(&snapshot.downloads),
            liked: core.read(cx).liked(),
            dj,
            texts,
            tinted: Tinted::new(),
            frame: PageFrame::default(),
            spot: PlayingSpot::new(),
            core,
            _changes: changes,
        };
        page.follow_cover(cx);
        page
    }

    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame != self.frame.frame {
            self.frame.frame = frame;
            cx.notify();
        }
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut dirty = false;

        if !Arc::ptr_eq(&snapshot.dj, &self.dj) {
            self.dj = Arc::clone(&snapshot.dj);
            self.texts = self.dj.set_tracks.iter().map(RowText::of).collect();
            self.follow_cover(cx);
            dirty = true;
        }
        if changed.playback && !Arc::ptr_eq(&snapshot.playback, &self.playback) {
            self.playback = Arc::clone(&snapshot.playback);
            self.now = now_playing(&self.playback);
            self.follow_cover(cx);
            dirty = true;
        }
        if changed.downloads && !Arc::ptr_eq(&snapshot.downloads, &self.downloads) {
            self.downloads = Arc::clone(&snapshot.downloads);
            dirty = true;
        }
        if changed.library {
            let liked = core.read(cx).liked();
            if !Arc::ptr_eq(&liked, &self.liked) {
                self.liked = liked;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    fn current_cover_url(&self) -> Option<&str> {
        let playing_in_set = self
            .now
            .and_then(|(id, _)| self.dj.set_tracks.iter().find(|t| t.id == id))
            .and_then(|t| t.cover_url.as_deref());
        playing_in_set.or_else(|| self.dj.set_tracks.first().and_then(|t| t.cover_url.as_deref()))
    }

    fn follow_cover(&mut self, cx: &mut Context<Self>) {
        let cover = self.current_cover_url().map(str::to_owned);
        self.tinted.follow(cover.as_deref(), &self.core, |this| &mut this.tinted, cx);
    }

    fn send_dj(&self, cmd: DjCmd, cx: &App) {
        self.core.read(cx).send(Command::Dj(cmd));
    }

    fn play_set_track(&self, start: usize, cx: &App) {
        let Some(track) = self.dj.set_tracks.get(start) else {
            return;
        };
        if let Some((id, _)) = self.now
            && id == track.id
        {
            self.core.read(cx).playback(PlaybackCmd::Toggle);
        } else {
            self.core.read(cx).playback(PlaybackCmd::Play { tracks: Arc::clone(&self.dj.set_tracks), start });
        }
    }

    fn save_set_as_playlist(&self, cx: &mut Context<Self>) {
        if self.dj.set_tracks.is_empty() {
            cx.emit(PageEvent::Notice(Notice::error("Nessun brano nel set corrente da salvare.")));
            return;
        }
        let name = set_playlist_name(&self.dj);
        self.core.read(cx).library(LibraryCmd::CreatePlaylist {
            id: Uuid::new_v4(),
            name: name.clone(),
            tracks: self.dj.set_tracks.to_vec(),
            pending: Vec::new(),
        });
        cx.emit(PageEvent::Notice(Notice::info(format!("Set salvato come playlist «{name}»."))));
    }

    fn orb_element(&self, side: f32, cover_tint: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        let scheme = md::scheme();
        let accent = md::c(scheme.primary);
        let phase = self.dj.phase;
        let is_playing = self.playback.is_playing();
        let should_animate = match phase {
            DjPhase::Speaking | DjPhase::Preparing => true,
            DjPhase::Playing => is_playing,
            DjPhase::Idle => false,
        };
        let ms = if should_animate && window.is_window_active() {
            cx.try_global::<MotionClock>().filter(|clock| !clock.reduce_motion()).map(MotionClock::elapsed_ms)
        } else {
            None
        };
        if ms.is_some() {
            request_refresh(window, cx, ORB_STEP_MS);
        }

        let rings = orb_rings(phase, is_playing, ms);
        let spin_deg = ms.map(|m| ((m % 2400) as f32 / 2400.0) * 360.0 - 90.0);
        let cover_url = self.current_cover_url().map(SharedString::from);
        let core_side = side * 0.44;

        let orb_canvas = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                paint_dj_orb(window, bounds, accent, cover_tint, &rings, phase, spin_deg);
            },
        )
        .absolute()
        .size_full();

        let center_badge: AnyElement = match cover_url {
            Some(url) => Cover::new(core_side).circle().url(Some(url)).into_any_element(),
            None => div()
                .size(dp(core_side))
                .rounded(r(identity::shape::ROUND))
                .bg(md::c(scheme.surface_container_high))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icons::SENSORS, accent).size(36.0))
                .into_any_element(),
        };

        div()
            .relative()
            .flex_none()
            .size(dp(side))
            .flex()
            .items_center()
            .justify_center()
            .child(orb_canvas)
            .child(div().relative().child(center_badge))
            .into_any_element()
    }

    fn caption_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let (kicker_label, live) = phase_status(self.dj.phase);
        let active = self.dj.is_active();
        let mute_icon = if self.dj.muted { sprite::ICON_MUTE } else { sprite::ICON_VOLUME };
        let mute_tip = if self.dj.muted { "Riattiva voce DJ" } else { "Disattiva voce DJ" };

        let caption_text: SharedString = match (&self.dj.caption, self.dj.phase) {
            (Some(text), _) => text.clone().into(),
            (None, DjPhase::Idle) => "Premi «Avvia DJ» per lasciare che il tuo DJ Psytify curi i prossimi brani e li presenti dal vivo.".into(),
            (None, _) => "Sto preparando la selezione e il commento per questo set…".into(),
        };

        let primary_label = if active { "Cambia Vibe" } else { "Avvia DJ" };
        let primary_icon = if active { sprite::ICON_SHUFFLE } else { sprite::ICON_PLAY };

        let mut controls = div()
            .pt(dp(S2))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(dp(S3))
            .child(
                Button::new("dj-primary-btn", primary_label).primary().large().icon(primary_icon).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let cmd = if this.dj.is_active() { DjCmd::SwitchVibe(None) } else { DjCmd::Start };
                        this.send_dj(cmd, cx);
                    }),
                ),
            )
            .child(Button::new("dj-next-set", "Nuovo set").secondary().large().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::NextSet, cx);
                },
            )));

        if active {
            controls = controls.child(
                Button::new("dj-stop-btn", "Ferma").ghost().icon(sprite::ICON_CLOSE).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.send_dj(DjCmd::Stop, cx);
                    },
                )),
            );
        }

        controls = controls.child(
            IconButton::new("dj-mute-voice", mute_icon)
                .soft()
                .selected(self.dj.muted)
                .tooltip(mute_tip, None)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::ToggleMute, cx);
                })),
        );

        let mut card_inner = div()
            .flex()
            .flex_col()
            .gap(dp(S3))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(dp(S2))
                    .child(live_kicker(kicker_label, live))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(dp(S2))
                            .child(Badge::new(
                                self.dj.effective_vibe.label().to_uppercase(),
                                BadgeKind::Quality,
                            ))
                            .children((self.dj.set_number > 0).then(|| {
                                div()
                                    .id_type(NUMERIC)
                                    .text_color(md::c(scheme.on_surface_variant))
                                    .child(format!("SET #{}", self.dj.set_number))
                            })),
                    ),
            )
            .child(div().id_type(PAGE_TITLE).text_color(md::c(scheme.on_surface)).child("Psytify DJ"))
            .child(
                div()
                    .id_type(BODY)
                    .text_size(dp(16.0))
                    .line_height(dp(24.0))
                    .text_color(md::c(scheme.on_surface))
                    .child(caption_text),
            );

        if let Some(err) = &self.dj.error {
            card_inner = card_inner.child(
                div()
                    .id_type(METADATA)
                    .text_color(md::c(scheme.error))
                    .child(format!("VOCE NON DISPONIBILE · {err}")),
            );
        }

        card_inner = card_inner.child(controls);

        Card::new().soft().child(card_inner).into_any_element()
    }

    fn selectors_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();

        let vibe_chips = DjVibe::ALL.into_iter().enumerate().map(|(ix, vibe)| {
            Chip::new(("dj-vibe", ix), vibe.label()).pill().selected(self.dj.vibe == vibe).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::SwitchVibe(Some(vibe)), cx);
                }),
            )
        });

        let voice_chips = DjVoice::ALL.into_iter().enumerate().map(|(ix, voice)| {
            Chip::new(("dj-voice", ix), voice.label()).selected(self.dj.voice == voice).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::SetVoice(voice), cx);
                },
            ))
        });

        div()
            .w_full()
            .px(dp(self.frame.margin()))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(dp(S4))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(S2))
                    .child(
                        div()
                            .id_type(METADATA)
                            .text_color(md::c(scheme.on_surface_variant))
                            .pr(dp(S2))
                            .child("VIBE"),
                    )
                    .children(vibe_chips),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(S2))
                    .child(
                        div()
                            .id_type(METADATA)
                            .text_color(md::c(scheme.on_surface_variant))
                            .pr(dp(S2))
                            .child("VOCE"),
                    )
                    .children(voice_chips),
            )
            .into_any_element()
    }

    fn tracklist_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let count = self.dj.set_tracks.len();
        let played = self.dj.tracks_played_in_set.min(count);
        let progress_meta =
            if count == 0 { "NESSUN BRANO".to_owned() } else { format!("{played}/{count} BRANI") };

        let header = div()
            .w_full()
            .px(dp(self.frame.margin()))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(dp(S3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(S3))
                    .child(
                        div()
                            .id_type(SECTION_TITLE)
                            .text_color(md::c(scheme.on_surface))
                            .child("In questo set"),
                    )
                    .child(
                        div()
                            .id_type(METADATA)
                            .text_color(md::c(scheme.on_surface_variant))
                            .child(progress_meta),
                    ),
            )
            .children((!self.dj.set_tracks.is_empty()).then(|| {
                Button::new("dj-save-playlist", "Salva set come Playlist")
                    .secondary()
                    .icon(sprite::ICON_PLUS)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.save_set_as_playlist(cx);
                    }))
            }));

        if self.dj.set_tracks.is_empty() {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(dp(S3))
                .child(header)
                .child(
                    div()
                        .px(dp(self.frame.margin()))
                        .py(dp(S5))
                        .id_type(BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Avvia il DJ o scegli una Vibe per generare un nuovo set di brani."),
                )
                .into_any_element();
        }

        let wide = self.frame.frame.inner >= 640.0;
        let rows = self.dj.set_tracks.iter().enumerate().filter_map(|(ix, track)| {
            let text = self.texts.get(ix)?;
            let data = TrackData {
                index: u32::try_from(ix + 1).unwrap_or(u32::MAX),
                title: text.title.clone(),
                artist: text.artist.clone(),
                album: text.album.clone(),
                duration: text.duration.clone(),
                liked: self.liked.contains(&track.id),
                download: download_state(&self.downloads, track),
                available: true,
                cover_url: text.cover_url.clone(),
            };
            let liked_track = track.clone();
            let dl_track = track.clone();
            let menu_track = track.clone();
            let mut row = TrackRow::new(("dj-set-row", ix), data)
                .soft()
                .show_album(wide)
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if plays(event) {
                        this.play_set_track(ix, cx);
                    }
                }))
                .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).library(LibraryCmd::ToggleLike(liked_track.clone()));
                }))
                .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).downloads(download_command(&this.downloads, &dl_track));
                }))
                .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                        track: menu_track.clone(),
                        at: event.position(),
                        from_playlist: None,
                    })));
                }));
            row = with_links(row, track, cx);
            if let Some((id, state)) = self.now
                && id == track.id
            {
                row = row.playing_at(state, &self.spot);
            }
            Some(self.frame.row(row))
        });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S3))
            .child(header)
            .child(div().w_full().flex().flex_col().children(rows))
            .into_any_element()
    }
}

impl Render for DjPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.spot.clear();
        self.frame.begin(window, None);

        let tint = self.tinted.tint(window);
        let cover_light = md::alpha(tint.light, 0.24);
        let orb_side = dj_orb_size(self.frame.frame.inner);
        let orb = self.orb_element(orb_side, cover_light, window, cx);
        let caption = self.caption_card(cx);
        let split = self.frame.frame.inner >= HERO_SPLIT_MIN;

        let hero = if split {
            div()
                .w_full()
                .px(dp(self.frame.margin()))
                .pt(dp(S6))
                .flex()
                .items_center()
                .gap(dp(S6))
                .child(orb)
                .child(div().flex_1().min_w_0().child(caption))
                .into_any_element()
        } else {
            div()
                .w_full()
                .px(dp(self.frame.margin()))
                .pt(dp(S5))
                .flex()
                .flex_col()
                .items_center()
                .gap(dp(S5))
                .child(orb)
                .child(div().w_full().child(caption))
                .into_any_element()
        };

        let hero_section = self.frame.wrap(hero, 0, window);
        let controls_section = self.frame.wrap(self.selectors_bar(cx), 1, window);
        let list_section = self.frame.wrap(self.tracklist_section(cx), 2, window);

        div()
            .id("dj-page")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .bg(md::window())
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
            .child(
                div()
                    .w_full()
                    .pb(dp(S6))
                    .flex()
                    .flex_col()
                    .gap(dp(S5))
                    .child(hero_section)
                    .child(controls_section)
                    .child(list_section),
            )
    }
}

fn paint_dj_orb(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    accent: Hsla,
    cover_light: Hsla,
    rings: &[(f32, f32); 4],
    phase: DjPhase,
    spin_deg: Option<f32>,
) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let half = side / 2.0;
    let cx0 = f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0;
    let cy0 = f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0;

    // Subtle cover-derived soft disc behind the rings.
    let ambient_r = half * rings[2].0;
    let ambient_diam = px(ambient_r * 2.0);
    window.paint_quad(
        fill(Bounds::centered_at(point(px(cx0), px(cy0)), size(ambient_diam, ambient_diam)), cover_light)
            .corner_radii(px(ambient_r)),
    );

    // Concentric geometric rings in accent-warm.
    for &(scale, alpha) in rings {
        let r_px = half * scale;
        let diam = px(r_px * 2.0);
        let mut color = accent;
        color.a *= alpha;
        window.paint_quad(
            gpui::outline(
                Bounds::centered_at(point(px(cx0), px(cy0)), size(diam, diam)),
                color,
                gpui::BorderStyle::Solid,
            )
            .corner_radii(px(r_px)),
        );
    }

    // Active speaking / preparing phase arc around the inner ring.
    if matches!(phase, DjPhase::Speaking | DjPhase::Preparing)
        && let Some(start_deg) = spin_deg
    {
        let arc_r = half * rings[1].0;
        let sweep = if phase == DjPhase::Speaking { 140.0 } else { 95.0 };
        let at = |deg: f32| {
            let rad = deg.to_radians();
            point(px(cx0 + arc_r * rad.cos()), px(cy0 + arc_r * rad.sin()))
        };
        let mut path = PathBuilder::stroke(px(2.5));
        path.move_to(at(start_deg));
        path.arc_to(point(px(arc_r), px(arc_r)), px(0.0), sweep > 180.0, true, at(start_deg + sweep));
        if let Ok(path) = path.build() {
            window.paint_path(path, accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_status_reports_expected_labels_and_live_flags() {
        assert_eq!(phase_status(DjPhase::Idle), ("DJ IN PAUSA", false));
        assert_eq!(phase_status(DjPhase::Preparing), ("PREPARAZIONE SET", true));
        assert_eq!(phase_status(DjPhase::Speaking), ("DJ IN ONDA", true));
        assert_eq!(phase_status(DjPhase::Playing), ("IN RIPRODUZIONE", true));
    }

    #[test]
    fn orb_rings_stay_static_under_reduced_motion_and_pulse_when_speaking() {
        let static_idle = orb_rings(DjPhase::Idle, false, None);
        let static_speaking = orb_rings(DjPhase::Speaking, true, None);
        assert_eq!(static_idle, static_speaking);

        let a = orb_rings(DjPhase::Speaking, true, Some(0));
        let b = orb_rings(DjPhase::Speaking, true, Some(350));
        assert_ne!(a, b);
        for (radius, alpha) in a.into_iter().chain(b) {
            assert!((0.40..=1.0).contains(&radius));
            assert!((0.05..=0.90).contains(&alpha));
        }
    }

    #[test]
    fn playlist_name_and_orb_size_are_well_formed() {
        let dj = DjView { effective_vibe: DjVibe::Notturno, set_number: 3, ..DjView::default() };
        assert_eq!(set_playlist_name(&dj), "Psytify DJ · Notturno #3");
        assert!(dj_orb_size(1000.0) > dj_orb_size(600.0));
    }
}
