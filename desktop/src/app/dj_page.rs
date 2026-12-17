//! «Psytify DJ» (`Page::Dj`, Expressive: a special listening experience, D-038).
//!
//! A full-height stage, not a card. Idle it is an inviting hero (a large «DJ», what it does, the one primary
//! action and the vibe and voice in mono). On air it shows the track the DJ is on (cover, title, artist), and
//! while the DJ speaks its caption reads as live subtitles beside a Lucide `mic-vocal` mark that breathes only
//! while the voice is really playing (`DjPhase::Speaking`) and is still under reduced motion. Below: the set
//! as a row of covers (played, now, next), then one control for the vibe and a quieter one for the voice, both
//! built from the same pill ([`Pick`]).
//!
//! Colour: the blurred cover of the track on (or the one playing) lies under the stage, darkened by a flat
//! `background` scrim so the text keeps AA (D-017). Everything else is the canonical palette; the accent only
//! marks the selection, the track on air and the focus. No painted shapes: every drawing is a Lucide glyph or a
//! cover.
//!
//! Keyboard (the page takes focus when it opens): Space starts or stops the DJ, N a new set, M mutes the voice,
//! 1 to 6 pick a vibe.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Window, canvas, div,
};
use psytify_core::api::Track;
use psytify_core::command::{Command, DjCmd, DjVibe, DjVoice, LibraryCmd, PlaybackCmd};
use psytify_core::snapshot::{DjPhase, DjView, PlaybackView};
use psytify_design::identity;
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::{BODY, METADATA, SECONDARY_BODY, SECTION_TITLE, TRACK_TITLE};
use psytify_design::sprite;
use uuid::Uuid;

use super::PageEvent;
use super::page_frame::PageFrame;
use super::track_list::{RowText, now_playing};
use crate::actions::TogglePlay;
use crate::components::button::Button;
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::icon_button::IconButton;
use crate::components::indicators::PlayState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::tile::Cover;
use crate::core_model::{Changed, CoreModel};
use crate::md::anim::{MotionClock, request_refresh};
use crate::md::icons::{self, Glyph, Icon};
use crate::md::progress::Spinner;
use crate::md::shape::{focus_ring, hairline_border, static_ring};
use crate::md::tint::Tinted;
use crate::notices::Notice;
use crate::theme::{IdText, dp, geist_weight, hairline, md, r};

/// The widest the stage's column grows (dp): the caption keeps a readable measure on a wide window.
const STAGE_MAX: f32 = 920.0;
/// From this column width (dp) the cover and the voice sit side by side.
const WIDE_MIN: f32 = 600.0;
/// From this column width (dp) the vibe pills also show their key.
const HINTS_MIN: f32 = 840.0;
/// The flat `background` scrim over the blurred cover: at 0.78 even a white cover leaves the stage dark enough
/// for `text-primary` (about 7:1) and the lifted secondary text (about 5:1).
const SCRIM: f32 = 0.78;
/// How secondary text is lifted towards `text-primary` over the cover light (the canonical `text-secondary`
/// alone is 3.6:1 there).
const MUTED_LIFT: f32 = 0.4;
/// Refresh cadence (ms) of the breathing voice mark.
const VOICE_STEP_MS: u64 = 50;
/// The voice mark's breath (ms): one slow cycle.
const VOICE_BREATH_MS: f32 = 1400.0;

/// Returns `(kicker_label, is_live)` for the DJ phase. Pure.
pub fn phase_status(phase: DjPhase) -> (&'static str, bool) {
    match phase {
        DjPhase::Idle => ("DJ IN PAUSA", false),
        DjPhase::Preparing => ("PREPARO IL SET", true),
        DjPhase::Speaking => ("DJ IN ONDA", true),
        DjPhase::Playing => ("IN RIPRODUZIONE", true),
    }
}

/// The small label over the caption: who speaks, from the real phase. Pure.
pub fn speaker_label(voice: DjVoice, phase: DjPhase, muted: bool) -> String {
    let who = voice.label().to_uppercase();
    match phase {
        DjPhase::Speaking => format!("DJ · {who} STA PARLANDO"),
        DjPhase::Preparing => format!("DJ · {who} PREPARA IL SET"),
        DjPhase::Playing if muted => "DJ · VOCE DISATTIVATA".to_owned(),
        DjPhase::Playing | DjPhase::Idle => "DJ · ULTIMO INTERVENTO".to_owned(),
    }
}

/// Where the track on stage is in the set: «ORA IN ONDA · 02/05», or «A SEGUIRE» before the set plays. Pure.
pub fn stage_label(index: Option<usize>, count: usize) -> String {
    match index {
        Some(ix) => format!("ORA IN ONDA · {:02}/{count:02}", ix + 1),
        None => "A SEGUIRE".to_owned(),
    }
}

/// The set header's mono line: «SET 2 · BRANO 1/5», or «SET 2 · 5 BRANI» before the set plays. Pure.
pub fn set_line(set_number: u32, index: Option<usize>, count: usize) -> String {
    let set = set_number.max(1);
    match index {
        Some(ix) => format!("SET {set} · BRANO {}/{count}", ix + 1),
        None => format!("SET {set} · {count} BRANI"),
    }
}

/// Position of the track `now` in the set, if it is one of its tracks. Pure.
pub fn current_index(set: &[Track], now: Option<Uuid>) -> Option<usize> {
    let id = now?;
    set.iter().position(|track| track.id == id)
}

/// The vibe key `1` to `6` picks. Pure.
pub fn vibe_for_key(key: &str) -> Option<DjVibe> {
    let ix = key.parse::<usize>().ok()?.checked_sub(1)?;
    DjVibe::ALL.get(ix).copied()
}

/// The idle hero's mono summary of what a start will use. Pure.
pub fn idle_summary(dj: &DjView) -> String {
    format!("VIBE {} · VOCE {}", dj.vibe.label().to_uppercase(), dj.voice.label().to_uppercase())
}

/// The Lucide glyph of a vibe. Pure.
pub fn vibe_glyph(vibe: DjVibe) -> Glyph {
    match vibe {
        DjVibe::Auto => icons::INSIGHTS,
        DjVibe::Energia => icons::BOLT,
        DjVibe::Notturno => icons::MOON,
        DjVibe::Classici => icons::HISTORY,
        DjVibe::Scoperta => icons::EXPLORE,
        DjVibe::Focus => icons::CENTER_FOCUS,
    }
}

/// Formats the playlist name when saving the active DJ set. Pure.
pub fn set_playlist_name(dj: &DjView) -> String {
    let set_num = dj.set_number.max(1);
    format!("Psytify DJ · {} #{set_num}", dj.effective_vibe.label())
}

/// How opaque the voice mark is `ms` into the clock: a slow breath between 55 % and 100 %. Pure; it is only
/// asked while the voice really plays and motion is not reduced.
pub fn voice_breath(ms: u64) -> f32 {
    let phase = (ms as f32 % VOICE_BREATH_MS) / VOICE_BREATH_MS;
    0.55 + 0.45 * (0.5 + 0.5 * (phase * std::f32::consts::TAU).sin())
}

/// The room (dp) the on-air ring and its gap take on each side of a set tile's cover.
const TILE_RING: f32 = 5.0;
/// The on-air ring's own width (`border_2`).
const RING_W: f32 = 2.0;

/// The cover side of a set tile that lets `count` tiles share `width` dp in one row (never smaller than 96 or
/// larger than 148). Pure.
pub fn set_tile_side(width: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    // Each tile is its cover plus the ring's `TILE_RING` on both sides.
    ((width - S4 * (count - 1.0)) / count - 2.0 * TILE_RING).clamp(96.0, 148.0)
}

/// Secondary text over the stage: the scheme's `text-secondary` lifted towards `text-primary`.
fn muted() -> Hsla {
    let scheme = md::scheme();
    md::c(md::lerp(scheme.on_surface_variant, scheme.on_surface, MUTED_LIFT))
}

/// The small mono caps label (`METADATA`), in the lifted secondary colour.
fn mono(text: impl Into<SharedString>) -> gpui::Div {
    div().min_w_0().id_type(METADATA).text_color(muted()).child(text.into())
}

pub struct DjPage {
    core: Entity<CoreModel>,
    dj: Arc<DjView>,
    playback: Arc<PlaybackView>,
    now: Option<(Uuid, PlayState)>,
    texts: Vec<RowText>,
    tinted: Tinted,
    frame: PageFrame,
    spot: PlayingSpot,
    focus: FocusHandle,
    focus_on_enter: bool,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for DjPage {}

impl Focusable for DjPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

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
            dj,
            texts,
            tinted: Tinted::new(),
            frame: PageFrame::default(),
            spot: PlayingSpot::new(),
            focus: cx.focus_handle(),
            focus_on_enter: false,
            core,
            _changes: changes,
        };
        page.follow_cover(cx);
        page
    }

    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        self.focus_on_enter = true;
        cx.notify();
    }

    fn set_frame(&mut self, frame: crate::components::frame::Frame, cx: &mut Context<Self>) {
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
            dirty = true;
        }
        if changed.playback && !Arc::ptr_eq(&snapshot.playback, &self.playback) {
            self.playback = Arc::clone(&snapshot.playback);
            self.now = now_playing(&self.playback);
            dirty = true;
        }
        if dirty {
            self.follow_cover(cx);
            cx.notify();
        }
    }

    /// The set track the DJ is on, if the playing track is one of the set.
    fn current(&self) -> Option<usize> {
        current_index(&self.dj.set_tracks, self.now.map(|(id, _)| id))
    }

    /// The cover that lights the stage: the track on air, else the set's first, else the one playing.
    fn current_cover_url(&self) -> Option<&str> {
        let set = &self.dj.set_tracks;
        let on_air = self.current().and_then(|ix| set.get(ix));
        on_air
            .or_else(|| set.first())
            .or_else(|| self.playback.queue.current())
            .and_then(|track| track.cover_url.as_deref())
    }

    fn follow_cover(&mut self, cx: &mut Context<Self>) {
        let cover = self.current_cover_url().map(str::to_owned);
        self.tinted.follow(cover.as_deref(), &self.core, |this| &mut this.tinted, cx);
    }

    fn send_dj(&self, cmd: DjCmd, cx: &App) {
        self.core.read(cx).send(Command::Dj(cmd));
    }

    /// Space: start the DJ, or stop it.
    fn toggle_dj(&self, cx: &App) {
        self.send_dj(if self.dj.is_active() { DjCmd::Stop } else { DjCmd::Start }, cx);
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

    fn on_key(&self, key: &str, cx: &App) -> bool {
        match key {
            "space" => self.toggle_dj(cx),
            "n" if self.dj.is_active() => self.send_dj(DjCmd::NextSet, cx),
            "m" => self.send_dj(DjCmd::ToggleMute, cx),
            other => {
                let Some(vibe) = vibe_for_key(other) else { return false };
                self.send_dj(DjCmd::SwitchVibe(Some(vibe)), cx);
            }
        }
        true
    }

    /// The cover of the track on stage over the blurred one that lights the page.
    fn backdrop(&self) -> AnyElement {
        let scheme = md::scheme();
        let mut layer = div().absolute().top_0().left_0().size_full().overflow_hidden().bg(md::window());
        if let Some(blurred) = self.tinted.backdrop() {
            layer = layer.child(
                gpui::img(blurred).absolute().top_0().left_0().size_full().object_fit(gpui::ObjectFit::Cover),
            );
        }
        layer
            .child(div().absolute().top_0().left_0().size_full().bg(md::alpha(scheme.background, SCRIM)))
            .into_any_element()
    }

    /// The top line: the live state at the left, the set at the right.
    fn kicker(&self, index: Option<usize>) -> AnyElement {
        let scheme = md::scheme();
        let (label, live) = phase_status(self.dj.phase);
        let count = self.dj.set_tracks.len();
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(dp(S3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(S2))
                    .children(self.dj.is_active().then(|| {
                        gpui::img(crate::md::brand::dj_icon())
                            .flex_none()
                            .size(dp(24.0))
                            .rounded(r(identity::shape::S))
                            .object_fit(gpui::ObjectFit::Cover)
                    }))
                    .children(live.then(|| {
                        div()
                            .flex_none()
                            .size(dp(6.0))
                            .rounded(r(identity::shape::ROUND))
                            .bg(md::c(scheme.primary))
                    }))
                    .child(mono(label)),
            )
            .children(
                (self.dj.is_active() && count > 0).then(|| mono(set_line(self.dj.set_number, index, count))),
            )
            .into_any_element()
    }

    /// Idle: the invitation.
    fn hero(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let start =
            Button::new("dj-start", "Avvia il DJ").primary().large().icon(sprite::ICON_PLAY).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::Start, cx);
                }),
            );
        // The DJ has a face and a name: the turntable mark large, «Psytify DJ» and its tagline beside it.
        let mark = gpui::img(crate::md::brand::dj_icon())
            .flex_none()
            .size(dp(144.0))
            .rounded(r(identity::shape::TILE))
            .object_fit(gpui::ObjectFit::Cover);
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(S4))
            .child(
                div().flex().flex_wrap().items_center().gap(dp(S5)).child(mark).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(dp(S1))
                        .child(mono("PSYTIFY · RADIO PERSONALE"))
                        .child(
                            div()
                                .id_type(identity::typography::DISPLAY)
                                .text_size(dp(64.0))
                                .line_height(dp(68.0))
                                .text_color(md::c(scheme.on_surface))
                                .child("Psytify DJ"),
                        )
                        .child(
                            div()
                                .id_type(BODY)
                                .text_size(dp(20.0))
                                .line_height(dp(28.0))
                                .text_color(md::c(scheme.primary))
                                .child("Il tuo DJ personale"),
                        ),
                ),
            )
            .child(
                div()
                    .id_type(BODY)
                    .text_size(dp(18.0))
                    .line_height(dp(28.0))
                    .max_w(dp(520.0))
                    .text_color(muted())
                    .child(
                        "Sceglie i brani al posto tuo e li presenta a voce, tra una canzone e l'altra: \
                         un set alla volta, sul tuo gusto.",
                    ),
            )
            .child(
                div()
                    .pt(dp(S2))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(S4))
                    .child(start)
                    .child(mono(idle_summary(&self.dj))),
            )
            .children(self.error_line())
            .into_any_element()
    }

    /// On air: the track, the voice and the controls.
    fn stage(&self, wide: bool, width: f32, index: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let set = &self.dj.set_tracks;
        let shown = index.or(if set.is_empty() { None } else { Some(0) });
        let text = shown.and_then(|ix| self.texts.get(ix));
        let side = if wide { (width * 0.34).clamp(200.0, 280.0) } else { width.min(320.0) };

        let cover =
            Cover::new(side).url(text.and_then(|t| t.cover_url.clone())).radius(identity::shape::TILE);

        let (title, artist) = text.map_or_else(
            || (SharedString::from("Il tuo DJ"), SharedString::from("Sto scegliendo i brani")),
            |t| (t.title.clone(), t.artist.clone()),
        );

        let track_block = div()
            .flex()
            .flex_col()
            .gap(dp(S1))
            .child(mono(stage_label(index, set.len())))
            .child(
                div()
                    .id_type(identity::typography::PAGE_TITLE)
                    .text_size(dp(32.0))
                    .line_height(dp(38.0))
                    .text_color(md::c(scheme.on_surface))
                    .child(title),
            )
            .child(
                div()
                    .id_type(BODY)
                    .text_size(dp(16.0))
                    .line_height(dp(24.0))
                    .text_color(muted())
                    .child(artist),
            );

        let info = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap(dp(S5))
            .child(track_block)
            .child(self.voice_block(if wide { width - side - S6 } else { width }))
            .child(self.controls(cx))
            .children(self.error_line());

        if wide {
            div().w_full().flex().items_center().gap(dp(S6)).child(cover).child(info).into_any_element()
        } else {
            div().w_full().flex().flex_col().gap(dp(S5)).child(cover).child(info).into_any_element()
        }
    }

    /// The DJ's own words: live subtitles while it speaks, a skeleton while the set is prepared, the last
    /// line quietly after.
    fn voice_block(&self, room: f32) -> AnyElement {
        let scheme = md::scheme();
        let phase = self.dj.phase;
        let label = speaker_label(self.dj.voice, phase, self.dj.muted);
        let lead: AnyElement = match phase {
            DjPhase::Preparing => Spinner::new().side(14.0).color(muted()).into_any_element(),
            DjPhase::Speaking => VoiceMark { color: md::c(scheme.primary), live: true }.into_any_element(),
            _ => VoiceMark { color: muted(), live: false }.into_any_element(),
        };
        let head = div().flex().items_center().gap(dp(S2)).child(lead).child(mono(label));

        let body: AnyElement = match (phase, &self.dj.caption) {
            (DjPhase::Preparing, _) => skeleton(),
            (DjPhase::Speaking, Some(caption)) => div()
                .id_type(SECTION_TITLE)
                .text_size(dp(if room >= 520.0 { 24.0 } else { 21.0 }))
                .line_height(dp(if room >= 520.0 { 34.0 } else { 30.0 }))
                .font_weight(geist_weight(500))
                .text_color(md::c(scheme.on_surface))
                .child(caption.clone())
                .into_any_element(),
            (_, Some(caption)) => div()
                .id_type(BODY)
                .text_size(dp(15.0))
                .line_height(dp(22.0))
                .text_color(muted())
                .child(caption.clone())
                .into_any_element(),
            (_, None) => div().into_any_element(),
        };
        div().flex().flex_col().gap(dp(S3)).child(head).child(body).into_any_element()
    }

    /// Stop, new set, mute: round icon buttons.
    fn controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let mute_icon = if self.dj.muted { sprite::ICON_MUTE } else { sprite::ICON_VOLUME };
        let mute_tip = if self.dj.muted { "Riattiva la voce del DJ" } else { "Silenzia la voce del DJ" };
        div()
            .flex()
            .items_center()
            .gap(dp(S3))
            .child(
                IconButton::new("dj-stop", icons::ICON_STOP)
                    .primary()
                    .size(48.0)
                    .glyph_size(20.0)
                    .tooltip("Ferma il DJ", Some("Spazio"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_dj(DjCmd::Stop, cx))),
            )
            .child(
                IconButton::new("dj-next-set", sprite::ICON_NEXT)
                    .soft()
                    .bright()
                    .size(44.0)
                    .glyph_size(20.0)
                    .tooltip("Cambia set", Some("N"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_dj(DjCmd::NextSet, cx))),
            )
            .child(
                IconButton::new("dj-mute", mute_icon)
                    .soft()
                    .bright()
                    .selected(self.dj.muted)
                    .size(44.0)
                    .glyph_size(20.0)
                    .tooltip(mute_tip, Some("M"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_dj(DjCmd::ToggleMute, cx))),
            )
            .into_any_element()
    }

    /// One quiet line when the DJ could not prepare a set; the music is never stopped by it.
    fn error_line(&self) -> Option<AnyElement> {
        let err = self.dj.error.as_ref()?;
        Some(
            div()
                .flex()
                .items_center()
                .gap(dp(S2))
                .child(Icon::new(icons::ERROR, md::c(md::scheme().error)).size(14.0))
                .child(
                    div()
                        .id_type(SECONDARY_BODY)
                        .text_color(muted())
                        .child(format!("Non riesco a preparare il set ({err}). Riprova tra poco.")),
                )
                .into_any_element(),
        )
    }

    /// The set as a row of covers: played dimmed, the one on air ringed, the next ones plain.
    fn set_strip(&self, width: f32, index: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let set = &self.dj.set_tracks;
        let side = set_tile_side(width, set.len());
        let tiles = set.iter().enumerate().filter_map(|(ix, _)| {
            let text = self.texts.get(ix)?;
            let state = match index {
                Some(now) if ix == now => TileState::Now,
                Some(now) if ix < now => TileState::Played,
                _ => TileState::Next,
            };
            Some(
                SetTile {
                    id: ("dj-set-track", ix).into(),
                    side,
                    number: ix + 1,
                    title: text.title.clone(),
                    artist: text.artist.clone(),
                    cover: text.cover_url.clone(),
                    state,
                    on_click: Some(std::rc::Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.play_set_track(ix, cx);
                    }))),
                }
                .into_any_element(),
            )
        });
        let header = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(dp(S3))
            .child(
                div()
                    .id_type(SECTION_TITLE)
                    .text_color(md::c(md::scheme().on_surface))
                    .child("Prossimi nel set"),
            )
            .child(
                Button::new("dj-save-playlist", "Salva come playlist")
                    .ghost()
                    .icon(sprite::ICON_PLUS)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_set_as_playlist(cx))),
            );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S4))
            .child(header)
            .child(div().w_full().flex().flex_wrap().gap(dp(S4)).children(tiles))
            .into_any_element()
    }

    /// The vibe (one pill each, with its icon and its key) and, quieter, the voice.
    fn pickers(&self, hints: bool, cx: &mut Context<Self>) -> AnyElement {
        let vibes = DjVibe::ALL.into_iter().enumerate().map(|(ix, vibe)| {
            let pick = Pick::new(("dj-vibe", ix), vibe.label()).glyph(vibe_glyph(vibe));
            // The key beside each vibe, when the row has the room for six of them on one line.
            let pick = if hints { pick.hint(format!("{}", ix + 1)) } else { pick };
            pick.selected(self.dj.vibe == vibe).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.send_dj(DjCmd::SwitchVibe(Some(vibe)), cx);
            }))
        });
        let voices = DjVoice::ALL.into_iter().enumerate().map(|(ix, voice)| {
            Pick::new(("dj-voice", ix), voice.label()).compact().selected(self.dj.voice == voice).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::SetVoice(voice), cx);
                }),
            )
        });
        let group = |label: AnyElement, picks: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(dp(S3))
                .child(label)
                .child(div().flex().flex_wrap().items_center().gap(dp(S2)).children(picks))
        };
        let vibe_label =
            mono(if self.dj.is_active() { "ATMOSFERA · CAMBIA SET" } else { "ATMOSFERA · SCEGLI E PARTI" });
        let voice_label = div()
            .flex()
            .items_center()
            .gap(dp(S2))
            .child(Icon::new(icons::LYRICS, muted()).size(14.0))
            .child(mono("VOCE"));
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap(dp(S5))
            .child(group(vibe_label.into_any_element(), vibes.map(IntoElement::into_any_element).collect()))
            .child(group(voice_label.into_any_element(), voices.map(IntoElement::into_any_element).collect()))
            .into_any_element()
    }
}

/// Three quiet bars where the caption will be (the set is being prepared): still, nothing invented.
fn skeleton() -> AnyElement {
    let scheme = md::scheme();
    let bar = |share: f32| {
        div()
            .h(dp(16.0))
            .w(gpui::relative(share))
            .rounded(r(identity::shape::ROUND))
            .bg(md::alpha(scheme.on_surface, 0.10))
    };
    div().flex().flex_col().gap(dp(S3)).child(bar(1.0)).child(bar(0.92)).child(bar(0.6)).into_any_element()
}

impl Render for DjPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.spot.clear();
        self.frame.begin(window, None);
        if self.focus_on_enter {
            self.focus_on_enter = false;
            window.focus(&self.focus, cx);
        }
        // Drives the cover colour's fade and the texture swap; the stage itself reads the blurred cover.
        let _ = self.tinted.tint(window);

        let inner = self.frame.frame.inner;
        let width = inner.min(STAGE_MAX);
        let wide = width >= WIDE_MIN;
        let index = self.current();
        let active = self.dj.is_active();

        let top = self.frame.wrap(self.kicker(index), 0, window);
        let main = if active { self.stage(wide, width, index, cx) } else { self.hero(cx) };
        let main = self.frame.wrap(main, 1, window);
        let mut lower = div().w_full().flex().flex_col().gap(dp(S6));
        if active && !self.dj.set_tracks.is_empty() {
            lower = lower.child(self.set_strip(width, index, cx));
        }
        lower = lower.child(self.pickers(width >= HINTS_MIN, cx));
        let lower = self.frame.wrap(lower.into_any_element(), 2, window);

        let column = div()
            .w_full()
            .max_w(dp(STAGE_MAX))
            .min_h_full()
            .flex()
            .flex_col()
            .gap(dp(S6))
            .pt(dp(S6))
            .pb(dp(S7))
            .child(top)
            .child(div().flex_1().flex().flex_col().justify_center().child(main))
            .child(lower);

        div()
            .id("dj-page")
            .key_context("DjPage")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(md::window())
            .on_action(cx.listener(|this, _: &TogglePlay, _, cx| {
                this.toggle_dj(cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let m = &event.keystroke.modifiers;
                if m.control || m.alt || m.platform {
                    return;
                }
                if this.on_key(event.keystroke.key.as_str(), cx) {
                    cx.stop_propagation();
                }
            }))
            .child(self.backdrop())
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
            .child(
                div()
                    .id("dj-scroll")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .items_center()
                    .px(dp(self.frame.margin()))
                    .child(column),
            )
    }
}

/// The Lucide `mic-vocal` mark of the voice. While the voice plays (and motion is not reduced) its opacity
/// follows [`voice_breath`]; otherwise it is still.
#[derive(IntoElement)]
struct VoiceMark {
    color: Hsla,
    live: bool,
}

impl RenderOnce for VoiceMark {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self { color, live } = self;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let ms = if live && window.is_window_active() {
                    cx.try_global::<MotionClock>().filter(|c| !c.reduce_motion()).map(MotionClock::elapsed_ms)
                } else {
                    None
                };
                let mut tint = color;
                if let Some(ms) = ms {
                    tint.a *= voice_breath(ms);
                    request_refresh(window, cx, VOICE_STEP_MS);
                }
                icons::paint(icons::LYRICS, bounds, tint, window, cx);
            },
        )
        .flex_none()
        .size(dp(16.0))
    }
}

/// The one pill of the page, for the vibe (40 dp, icon, key hint) and the voice (32 dp, text only). Rest: a
/// faint wash; selected: the elevated surface, the label in medium weight, an accent icon and a hairline in the
/// accent (a shape and a weight, not a colour alone); focus: the outset ring.
#[derive(IntoElement)]
struct Pick {
    id: ElementId,
    label: SharedString,
    glyph: Option<Glyph>,
    hint: Option<SharedString>,
    selected: bool,
    compact: bool,
    on_click: Option<OnClick>,
}

impl Pick {
    fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            glyph: None,
            hint: None,
            selected: false,
            compact: false,
            on_click: None,
        }
    }

    fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Pick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let t = v.hover_t;
        let (fill, text, icon) = if self.selected {
            (md::c(scheme.surface_container_highest), md::c(scheme.on_surface), md::c(scheme.primary))
        } else if v.pressed {
            (md::alpha(scheme.on_surface, 0.16), md::c(scheme.on_surface), md::c(scheme.on_surface))
        } else {
            let tint = md::c(md::lerp(
                md::lerp(scheme.on_surface_variant, scheme.on_surface, MUTED_LIFT),
                scheme.on_surface,
                t,
            ));
            (md::alpha(scheme.on_surface, 0.06 + 0.06 * t), tint, tint)
        };
        let mut pill = wired
            .element
            .relative()
            .flex_none()
            .h(dp(if self.compact { 32.0 } else { 40.0 }))
            .px(dp(if self.compact { 14.0 } else { 16.0 }))
            .gap(dp(S2))
            .rounded(r(identity::shape::PILL))
            .bg(fill)
            .flex()
            .items_center()
            .justify_center()
            .text_color(text)
            .whitespace_nowrap()
            .id_type(if self.compact { SECONDARY_BODY } else { TRACK_TITLE });
        if self.selected {
            pill = hairline_border(pill, hairline(window)).border_color(md::alpha(scheme.primary, 0.55));
            pill = pill.font_weight(geist_weight(500));
        }
        if let Some(glyph) = self.glyph {
            pill = pill.child(Icon::new(glyph, icon).size(16.0));
        }
        pill = pill.child(div().child(self.label));
        if let Some(hint) = self.hint {
            pill = pill.child(div().id_type(METADATA).text_color(muted()).child(hint));
        }
        let ring = if v.force_ring {
            static_ring(identity::shape::PILL)
        } else {
            focus_ring(identity::shape::PILL, wired.focus.clone())
        };
        with_click(pill.child(ring), self.on_click)
    }
}

/// Where a set track is relative to the one on air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileState {
    Played,
    Now,
    Next,
}

/// One track of the set: its cover (ringed in the accent when it is on air), its number and its text. A click
/// plays it.
#[derive(IntoElement)]
struct SetTile {
    id: ElementId,
    side: f32,
    number: usize,
    title: SharedString,
    artist: SharedString,
    cover: Option<SharedString>,
    state: TileState,
    on_click: Option<OnClick>,
}

impl RenderOnce for SetTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let t = wired.visual.hover_t;
        let now = self.state == TileState::Now;
        let ring = if now { md::c(scheme.primary) } else { gpui::transparent_black() };
        let title = md::c(md::lerp(
            scheme.on_surface_variant,
            scheme.on_surface,
            if now { 1.0 } else { 0.55 + 0.45 * t },
        ));
        let number = div().id_type(METADATA).text_color(if now { md::c(scheme.primary) } else { muted() });
        let number = if now {
            number.child(format!("{:02} · ORA", self.number))
        } else {
            number.child(format!("{:02}", self.number))
        };
        let mut tile = wired
            .element
            .relative()
            .flex_none()
            .w(dp(self.side + 2.0 * TILE_RING))
            .flex()
            .flex_col()
            .gap(dp(S2))
            .child(
                div()
                    .p(dp(TILE_RING - RING_W))
                    .rounded(r(identity::shape::TILE + TILE_RING))
                    .border_2()
                    .border_color(ring)
                    .child(Cover::new(self.side).url(self.cover).radius(identity::shape::TILE)),
            )
            .child(
                div()
                    .px(dp(TILE_RING))
                    .flex()
                    .flex_col()
                    .gap(dp(S1))
                    .child(number)
                    .child(div().id_type(TRACK_TITLE).text_color(title).truncate().child(self.title))
                    .child(div().id_type(SECONDARY_BODY).text_color(muted()).truncate().child(self.artist)),
            );
        if self.state == TileState::Played {
            tile = tile.opacity(0.55);
        }
        let focus = focus_ring(identity::shape::TILE, wired.focus.clone());
        with_click(tile.child(focus), self.on_click)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_status_reports_expected_labels_and_live_flags() {
        assert_eq!(phase_status(DjPhase::Idle), ("DJ IN PAUSA", false));
        assert_eq!(phase_status(DjPhase::Preparing), ("PREPARO IL SET", true));
        assert_eq!(phase_status(DjPhase::Speaking), ("DJ IN ONDA", true));
        assert_eq!(phase_status(DjPhase::Playing), ("IN RIPRODUZIONE", true));
    }

    #[test]
    fn the_speaker_label_follows_the_real_phase() {
        assert_eq!(speaker_label(DjVoice::Diego, DjPhase::Speaking, false), "DJ · DIEGO STA PARLANDO");
        assert_eq!(
            speaker_label(DjVoice::Isabella, DjPhase::Preparing, false),
            "DJ · ISABELLA PREPARA IL SET"
        );
        assert_eq!(speaker_label(DjVoice::Diego, DjPhase::Playing, true), "DJ · VOCE DISATTIVATA");
        assert_eq!(speaker_label(DjVoice::Giuseppe, DjPhase::Playing, false), "DJ · ULTIMO INTERVENTO");
    }

    #[test]
    fn the_set_lines_count_from_one_and_never_say_nessun_brano() {
        assert_eq!(stage_label(Some(1), 5), "ORA IN ONDA · 02/05");
        assert_eq!(stage_label(None, 5), "A SEGUIRE");
        assert_eq!(set_line(2, Some(0), 5), "SET 2 · BRANO 1/5");
        assert_eq!(set_line(0, None, 5), "SET 1 · 5 BRANI");
    }

    #[test]
    fn the_current_index_is_the_playing_track_when_it_is_in_the_set() {
        let track = |n: u128| Track {
            id: Uuid::from_u128(n),
            title: format!("t{n}"),
            track_no: None,
            duration_ms: 1000,
            audio_format: "flac".to_owned(),
            downloadable: false,
            has_video: false,
            video_ready: false,
            artist: psytify_core::api::models::ArtistRef::new(Uuid::from_u128(9), "a".to_owned()),
            album: None,
            licence: psytify_core::api::models::Licence {
                kind: "cc-by".to_owned(),
                attribution: "a".to_owned(),
            },
            cover_url: None,
            created_at: String::new(),
            released_on: None,
            original_released_on: None,
            popularity: None,
        };
        let set = [track(1), track(2), track(3)];
        assert_eq!(current_index(&set, Some(Uuid::from_u128(2))), Some(1));
        assert_eq!(current_index(&set, Some(Uuid::from_u128(7))), None);
        assert_eq!(current_index(&set, None), None);
        assert_eq!(current_index(&[], Some(Uuid::from_u128(1))), None);
    }

    #[test]
    fn keys_one_to_six_pick_the_vibes_in_order() {
        assert_eq!(vibe_for_key("1"), Some(DjVibe::Auto));
        assert_eq!(vibe_for_key("6"), Some(DjVibe::Focus));
        assert_eq!(vibe_for_key("0"), None);
        assert_eq!(vibe_for_key("7"), None);
        assert_eq!(vibe_for_key("n"), None);
    }

    #[test]
    fn every_vibe_has_its_own_glyph() {
        let all: Vec<Glyph> = DjVibe::ALL.into_iter().map(vibe_glyph).collect();
        for (ix, glyph) in all.iter().enumerate() {
            assert!(all.iter().skip(ix + 1).all(|other| other != glyph), "vibe {ix} shares its icon");
        }
    }

    #[test]
    fn the_voice_breath_stays_in_range_and_moves() {
        let samples: Vec<f32> = (0..14).map(|step| voice_breath(step * 100)).collect();
        assert!(samples.iter().all(|a| (0.55..=1.0).contains(a)));
        assert!(samples.iter().any(|a| (a - samples[0]).abs() > 0.2), "the breath must move");
        assert_eq!(voice_breath(0), voice_breath(1400), "a whole cycle returns");
    }

    #[test]
    fn set_tiles_share_the_row_within_their_bounds() {
        assert!((set_tile_side(880.0, 5) - 148.0).abs() < f32::EPSILON);
        assert!((set_tile_side(300.0, 5) - 96.0).abs() < f32::EPSILON);
        assert!(set_tile_side(500.0, 0) <= 148.0);
        let side = set_tile_side(700.0, 5);
        assert!((side + 2.0 * TILE_RING) * 5.0 + S4 * 4.0 <= 700.0 + 0.01);
    }

    #[test]
    fn idle_summary_and_playlist_name_are_well_formed() {
        let dj = DjView {
            effective_vibe: DjVibe::Notturno,
            vibe: DjVibe::Energia,
            voice: DjVoice::Isabella,
            set_number: 3,
            ..DjView::default()
        };
        assert_eq!(idle_summary(&dj), "VIBE ENERGIA · VOCE ISABELLA");
        assert_eq!(set_playlist_name(&dj), "Psytify DJ · Notturno #3");
    }
}
