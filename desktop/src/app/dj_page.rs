//! «Psytify DJ» (`Page::Dj`, Expressive: a special listening experience, D-038, D-049).
//!
//! The DJ is a character, and one talks to it. Idle: a panel in the accent's deep container with the DJ large
//! at the right, what it does, the one primary action and the field «Chiedi al DJ» with a few requests to try.
//! On air: the cover of the track with the DJ leaning on it, its mouth open only while its voice is really
//! playing (`DjPhase::Speaking`), and its words as live subtitles. Under the stage the same field: a request
//! in plain words («rock anni 80 per correre») and the next sets follow it, with its state said in words
//! (searching, playing, nothing found, failed). Below: the set as a row of covers (played, now, next), then the
//! vibe and, quieter, the voice, both built from the same pill ([`Pick`]).
//!
//! Colour: on air the blurred cover of the track lies under the stage, darkened by a flat `background` scrim so
//! the text keeps AA (D-017). Everything else is the canonical palette; the accent only marks the DJ's panel, the
//! selection, the track on air and the focus.
//!
//! Keyboard (the page takes focus when it opens): Space starts or stops the DJ, N a new set, M mutes the voice,
//! 1 to 6 pick a vibe, / goes to the field.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Subscription, Window, div,
};
use psytify_core::api::Track;
use psytify_core::command::{Command, DjCmd, DjVibe, DjVoice, LibraryCmd, MAX_REQUEST_CHARS, PlaybackCmd};
use psytify_core::snapshot::{DjAsk, DjAskState, DjPhase, DjView, PlaybackView};
use psytify_design::identity;
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::{BODY, METADATA, SECONDARY_BODY, SECTION_TITLE, TRACK_TITLE};
use psytify_design::sprite;
use psytify_design::tokens::motion::MOTION_FAST;
use uuid::Uuid;

use super::PageEvent;
use super::page_frame::PageFrame;
use super::track_list::{RowText, now_playing};
use crate::actions::TogglePlay;
use crate::components::button::Button;
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::cover_head::{self, CoverHead};
use crate::components::icon_button::IconButton;
use crate::components::indicators::PlayState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::search_field::SearchField;
use crate::components::tile::{Cover, LiveCover};
use crate::core_model::{Changed, CoreModel};
use crate::md::anim::request_refresh;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::progress::Spinner;
use crate::md::shape::{focus_ring, static_ring};
use crate::notices::Notice;
use crate::theme::{IdText, dp, geist_weight, md, r};

/// The widest the set and the pickers grow (dp).
const STAGE_MAX: f32 = 920.0;
/// From this column width (dp) the vibe pills also show their key.
const HINTS_MIN: f32 = 840.0;
/// The DJ in the head (dp), and the air between it and what it says.
const FACE: f32 = 72.0;
const FACE_AIR: f32 = 12.0;
/// The sizes of what the DJ says, as (size, line height) in dp, largest first.
const SPEECH: [(f32, f32); 3] = [(22.0, 30.0), (18.0, 26.0), (15.0, 22.0)];
/// How secondary text is lifted towards `text-primary` (the canonical `text-secondary` is too quiet beside it).
const MUTED_LIFT: f32 = 0.4;
/// The widest the request field and its button grow (dp).
const ASK_MAX: f32 = 560.0;
/// Requests to try: each one is understood by the core's parser (tested).
pub(super) const SUGGESTIONS: [&str; 4] =
    ["Rock anni 80", "Jazz per la sera", "Qualcosa per studiare", "Rap italiano per allenarmi"];

/// Returns `(kicker_label, is_live)` for the DJ phase. Pure.
pub fn phase_status(phase: DjPhase) -> (&'static str, bool) {
    match phase {
        DjPhase::Idle => ("DJ in pausa", false),
        DjPhase::Preparing => ("Preparo il set", true),
        DjPhase::Speaking => ("In onda", true),
        DjPhase::Playing => ("In onda", true),
    }
}

/// The set in a line: «Set 2 · 1 di 5», or «Set 2 · 5 brani» before it plays. Pure.
pub fn set_line(set_number: u32, index: Option<usize>, count: usize) -> String {
    let set = set_number.max(1);
    match index {
        Some(ix) => format!("Set {set} · {} di {count}", ix + 1),
        None => format!("Set {set} · {count} brani"),
    }
}

/// The size of a speech in a box `room` by `height` dp, and how many lines of it show when even the smallest does
/// not hold it all. Pure.
pub fn speech_size(text: &str, room: f32, height: f32) -> ((f32, f32), Option<usize>) {
    let lines = |size: f32| crate::md::moonlit::title_lines(text, size, room);
    if let Some(fits) = SPEECH.into_iter().find(|(size, line)| lines(*size) as f32 * line <= height) {
        return (fits, None);
    }
    let smallest = SPEECH[2];
    // A small positive count of lines: the truncation is intended.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let shown = (height / smallest.1).floor().max(1.0) as usize;
    (smallest, Some(shown))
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
    format!("Vibe {} · Voce {}", dj.vibe.label(), dj.voice.label())
}

/// What became of the request, in words. Pure.
pub fn ask_line(ask: &DjAsk) -> String {
    let text = &ask.text;
    match &ask.state {
        DjAskState::Searching => format!("Cerco «{text}»: intanto la musica continua."),
        DjAskState::Playing => format!("In onda la tua richiesta: «{text}»."),
        DjAskState::NotFound => {
            format!("Per «{text}» non ho trovato niente. Prova con un artista o un genere.")
        }
        DjAskState::Failed(err) => format!("Non riesco a cercare «{text}». {err}"),
    }
}

/// The glyph of a vibe. Pure.
pub fn vibe_glyph(vibe: DjVibe) -> Glyph {
    match vibe {
        DjVibe::Auto => icons::SPARKLES,
        DjVibe::Energia => icons::BOLT,
        DjVibe::Notturno => icons::MOON,
        DjVibe::Classici => icons::CASSETTE,
        DjVibe::Scoperta => icons::EXPLORE,
        DjVibe::Focus => icons::CENTER_FOCUS,
    }
}

/// Formats the playlist name when saving the active DJ set. Pure.
pub fn set_playlist_name(dj: &DjView) -> String {
    let set_num = dj.set_number.max(1);
    format!("Psytify DJ · {} #{set_num}", dj.effective_vibe.label())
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
    /// All of a speech too long for the head is shown under it.
    speech_open: bool,
    frame: PageFrame,
    spot: PlayingSpot,
    focus: FocusHandle,
    focus_on_enter: bool,
    ask: Entity<SearchField>,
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
        let this = cx.entity().downgrade();
        let ask = cx.new(|cx| {
            SearchField::new("dj-ask", "Un genere, un artista, un umore…", cx)
                .plain()
                .leading(icons::SPARKLES)
                .max_chars(MAX_REQUEST_CHARS)
                .on_escape(|window, cx| window.blur(cx))
                .on_submit(move |_, _, cx| {
                    let this = this.clone();
                    // After the field's own update: the page takes the text and empties it.
                    cx.defer(move |cx| {
                        this.update(cx, |this, cx| this.submit_ask(cx)).ok();
                    });
                })
        });
        Self {
            now: now_playing(&snapshot.playback),
            playback: Arc::clone(&snapshot.playback),
            dj,
            texts,
            speech_open: false,
            frame: PageFrame::default(),
            spot: PlayingSpot::new(),
            focus: cx.focus_handle(),
            focus_on_enter: false,
            ask,
            core,
            _changes: changes,
        }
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
            self.speech_open &= self.dj.caption == snapshot.dj.caption;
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
            cx.notify();
        }
    }

    /// The set track the DJ is on, if the playing track is one of the set.
    fn current(&self) -> Option<usize> {
        current_index(&self.dj.set_tracks, self.now.map(|(id, _)| id))
    }

    /// The cover of the head: the track on air, else the set's first, else the one playing.
    fn cover_url(&self) -> Option<SharedString> {
        let set = &self.dj.set_tracks;
        self.current()
            .and_then(|ix| set.get(ix))
            .or_else(|| set.first())
            .or_else(|| self.playback.queue.current())
            .and_then(|track| track.cover_url.clone())
            .map(SharedString::from)
    }

    fn send_dj(&self, cmd: DjCmd, cx: &App) {
        self.core.read(cx).send(Command::Dj(cmd));
    }

    /// Sends what the field says and empties it; an empty field does nothing.
    fn submit_ask(&mut self, cx: &mut Context<Self>) {
        let text = self.ask.update(cx, |field, cx| field.take(cx));
        self.ask_for(text.trim(), cx);
    }

    fn ask_for(&self, text: &str, cx: &App) {
        if !text.is_empty() {
            self.send_dj(DjCmd::Ask(text.to_owned()), cx);
        }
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

    /// The head (D-055): the cover of what plays; the DJ, what it is doing and the song at the top, and what it says
    /// as the headline.
    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let ink = md::c(scheme.on_surface);
        let active = self.dj.is_active();
        let margin = self.frame.margin();
        let page = self.frame.frame.inner + 2.0 * margin;
        let side = cover_head::side_for(page);
        let room = page - margin - side - cover_head::AIR;
        let index = self.current();
        let set = &self.dj.set_tracks;
        let (first, second): (String, SharedString) = if active {
            let (label, _) = phase_status(self.dj.phase);
            let line = if set.is_empty() {
                label.to_owned()
            } else {
                format!("{label} · {}", set_line(self.dj.set_number, index, set.len()))
            };
            let text = self.texts.get(index.unwrap_or(0));
            (
                line,
                text.map_or_else(
                    || "Sto scegliendo i brani".into(),
                    |text| format!("{} · {}", text.title, text.artist).into(),
                ),
            )
        } else {
            ("Psytify DJ".to_owned(), idle_summary(&self.dj).into())
        };
        let top = div()
            .flex()
            .items_center()
            .gap(dp(S3))
            .child(LiveDj { speaking: self.dj.phase == DjPhase::Speaking })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id_type(SECONDARY_BODY)
                            .text_size(dp(13.0))
                            .text_color(muted())
                            .truncate()
                            .child(first),
                    )
                    .child(div().id_type(BODY).text_color(ink).truncate().child(second)),
            );
        let height = side - 2.0 * cover_head::AIR - FACE - FACE_AIR;
        let words = |text: SharedString, (size, line): (f32, f32), color: Hsla| {
            div()
                .w_full()
                .id_type(SECTION_TITLE)
                .text_size(dp(size))
                .line_height(dp(line))
                .font_weight(geist_weight(600))
                .text_color(color)
                .child(text)
        };
        let mut rest = None;
        let headline: AnyElement = match (self.dj.phase, &self.dj.caption) {
            (DjPhase::Idle, _) => {
                let size = if room >= 420.0 { (40.0, 44.0) } else { (28.0, 34.0) };
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(words("Cosa mettiamo?".into(), size, ink))
                    .child(
                        div()
                            .pt(dp(S2))
                            .max_w(dp(400.0))
                            .id_type(BODY)
                            .text_color(muted())
                            .child("Sceglie i brani sul tuo gusto e te li presenta a voce."),
                    )
                    // On a narrow page the start goes under the head, as every head's buttons.
                    .children((page >= cover_head::NARROW).then(|| div().flex_1()))
                    .children((page >= cover_head::NARROW).then(|| self.start(cx)))
                    .into_any_element()
            }
            (DjPhase::Preparing, _) => skeleton(),
            (phase, Some(caption)) if !caption.trim().is_empty() => {
                // Its words are bright while it says them.
                let color = if phase == DjPhase::Speaking { ink } else { muted() };
                let text = SharedString::from(caption.to_string());
                let (size, clamp) = speech_size(&text, room, height);
                match clamp {
                    None => words(text, size, color).into_any_element(),
                    Some(lines) => {
                        if self.speech_open {
                            rest = Some(words(text.clone(), size, color).max_w(dp(STAGE_MAX)));
                        }
                        words(text, size, color)
                            .id("dj-speech")
                            .cursor(gpui::CursorStyle::PointingHand)
                            .line_clamp(lines)
                            .text_ellipsis()
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.speech_open = !this.speech_open;
                                cx.notify();
                            }))
                            .into_any_element()
                    }
                }
            }
            _ => words("Buon ascolto.".into(), SPEECH[0], muted()).into_any_element(),
        };
        let body = div()
            .size_full()
            .pt(dp(cover_head::AIR))
            .flex()
            .flex_col()
            .gap(dp(FACE_AIR))
            .child(top)
            .child(div().h(dp(height)).overflow_hidden().child(headline));
        let cover = self.cover_url();
        let art = match &cover {
            Some(_) => LiveCover::new("dj-cover", side, cover.clone()).radius(0.0).into_any_element(),
            // Nothing plays yet: the DJ itself is the picture.
            None => div()
                .size(dp(side))
                .bg(crate::components::poster::ground(0.0))
                .p(dp(side * 0.08))
                .child(
                    gpui::img(crate::md::brand::dj_character(false))
                        .size_full()
                        .object_fit(gpui::ObjectFit::Contain),
                )
                .into_any_element(),
        };
        let controls = if active {
            Some(self.controls(cx))
        } else {
            (page < cover_head::NARROW).then(|| self.start(cx))
        };
        let under = div()
            .flex()
            .flex_col()
            .gap(dp(S4))
            .children(rest)
            .children(controls)
            .children(self.error_line())
            .into_any_element();
        CoverHead::new("dj", side, margin, art, body).light(cover).under(Some(under)).into_any_element()
    }

    /// Idle: the start.
    fn start(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .child(Button::new("dj-start", "Avvia il DJ").primary().large().icon(sprite::ICON_PLAY).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.send_dj(DjCmd::Start, cx);
                }),
            ))
            .into_any_element()
    }

    /// «Chiedi al DJ»: the field, its button, what became of the last request, and a few to try.
    fn ask_block(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let state = self.dj.ask.as_ref().map(|ask| {
            let (lead, color): (AnyElement, Hsla) = match ask.state {
                DjAskState::Searching => {
                    (Spinner::new().side(14.0).color(muted()).into_any_element(), muted())
                }
                DjAskState::Playing => (
                    Icon::new(icons::CHECK, md::c(scheme.primary)).size(16.0).into_any_element(),
                    md::c(scheme.on_surface),
                ),
                DjAskState::NotFound => (
                    Icon::new(icons::SEARCH, muted()).size(16.0).into_any_element(),
                    md::c(scheme.on_surface),
                ),
                DjAskState::Failed(_) => (
                    Icon::new(icons::ERROR, md::c(scheme.error)).size(16.0).into_any_element(),
                    md::c(scheme.on_surface),
                ),
            };
            div()
                .flex()
                .items_center()
                .gap(dp(S2))
                .child(lead)
                .child(div().min_w_0().id_type(BODY).text_color(color).child(ask_line(ask)))
        });
        let suggestions = SUGGESTIONS.into_iter().enumerate().map(|(ix, text)| {
            Pick::new(("dj-suggestion", ix), text)
                .compact()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.ask_for(text, cx)))
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(S3))
            .child(div().id_type(SECTION_TITLE).text_color(md::c(scheme.on_surface)).child("Chiedi al DJ"))
            .child(
                div()
                    .w_full()
                    .max_w(dp(ASK_MAX))
                    .flex()
                    .items_center()
                    .gap(dp(S2))
                    .child(div().flex_1().min_w_0().child(self.ask.clone()))
                    .child(
                        Button::new("dj-ask-send", "Chiedi")
                            .large()
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.submit_ask(cx))),
                    ),
            )
            .children(state)
            .child(div().flex().flex_wrap().gap(dp(S2)).children(suggestions))
            .into_any_element()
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
            mono(if self.dj.is_active() { "Cambia atmosfera" } else { "Scegli un'atmosfera e parti" });
        let voice_label = div()
            .flex()
            .items_center()
            .gap(dp(S2))
            .child(Icon::new(icons::LYRICS, muted()).size(14.0))
            .child(mono("Voce"));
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
        let width = self.frame.frame.inner.min(STAGE_MAX);
        let index = self.current();
        let head = self.head(cx);
        let head = self.frame.wrap(head, 0, window);
        let mut lower = div().w_full().flex().flex_col().gap(dp(S6)).child(self.ask_block(cx));
        if self.dj.is_active() && !self.dj.set_tracks.is_empty() {
            lower = lower.child(self.set_strip(width, index, cx));
        }
        lower = lower.child(self.pickers(width >= HINTS_MIN, cx));
        let lower = self.frame.wrap(lower.into_any_element(), 1, window);
        let column =
            div().w_full().flex().flex_col().gap(dp(S6)).pb(dp(S7)).child(head).child(
                div().px(dp(self.frame.margin())).child(div().w_full().max_w(dp(STAGE_MAX)).child(lower)),
            );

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
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let m = &event.keystroke.modifiers;
                let field = this.ask.focus_handle(cx);
                // In the field the letters are text.
                if m.control || m.alt || m.platform || field.is_focused(window) {
                    return;
                }
                if event.keystroke.key == "/" {
                    window.focus(&field, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.on_key(event.keystroke.key.as_str(), cx) {
                    cx.stop_propagation();
                }
            }))
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
            .child(
                div()
                    .id("dj-scroll")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .overflow_y_scroll()
                    .child(column),
            )
    }
}

/// The DJ of the head: it opens its mouth only while the voice really plays and nods to the low end of what is
/// being heard (D-054). Still in silence, with reduced motion and in a window that is not the active one.
#[derive(IntoElement)]
struct LiveDj {
    speaking: bool,
}

/// How far the DJ nods on the strongest beat, in dp, and how often it looks at the sound.
const NOD: f32 = 5.0;
const NOD_STEP_MS: u64 = 50;

impl RenderOnce for LiveDj {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let still = crate::motion::reduced(cx) || !window.is_window_active();
        let beat = psytify_core::player::level::levels().filter(|_| !still).map_or(0.0, |[low, _, _]| low);
        if beat > 0.0 || (self.speaking && !still) {
            request_refresh(window, cx, NOD_STEP_MS);
        }
        let nod = crate::motion::follow("dj-nod", beat, MOTION_FAST, window, cx);
        div().flex_none().relative().size(dp(FACE)).child(
            gpui::img(crate::md::brand::dj_character(self.speaking))
                .absolute()
                .left_0()
                .top(dp(NOD * nod))
                .size(dp(FACE))
                .object_fit(gpui::ObjectFit::Contain),
        )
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
            (md::c(scheme.on_surface), md::window(), md::window())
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
            pill = pill.font_weight(geist_weight(500));
        }
        if let Some(glyph) = self.glyph {
            pill = pill.child(Icon::new(glyph, icon).size(16.0));
        }
        pill = pill.child(div().child(self.label));
        if let Some(hint) = self.hint {
            pill = pill.child(div().id_type(METADATA).text_color(text.opacity(0.7)).child(hint));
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
            number.child(format!("{} · Ora", self.number))
        } else {
            number.child(self.number.to_string())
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
        assert_eq!(phase_status(DjPhase::Idle), ("DJ in pausa", false));
        assert_eq!(phase_status(DjPhase::Preparing), ("Preparo il set", true));
        assert_eq!(phase_status(DjPhase::Speaking), ("In onda", true));
        assert_eq!(phase_status(DjPhase::Playing), ("In onda", true));
    }

    #[test]
    fn the_set_lines_count_from_one_and_never_say_nessun_brano() {
        assert_eq!(set_line(2, Some(0), 5), "Set 2 · 1 di 5");
        assert_eq!(set_line(0, None, 5), "Set 1 · 5 brani");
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
    fn every_suggestion_is_a_request_the_dj_understands() {
        for text in SUGGESTIONS {
            let request = psytify_core::command::DjRequest::parse(text);
            assert!(request.is_some_and(|request| !request.queries().is_empty()), "{text}");
        }
    }

    #[test]
    fn the_request_line_says_what_became_of_it() {
        let ask = |state| ask_line(&DjAsk { text: "jazz".to_owned(), state });
        assert!(ask(DjAskState::Searching).contains("«jazz»"));
        assert!(ask(DjAskState::NotFound).contains("non ho trovato"));
        assert_ne!(ask(DjAskState::Playing), ask(DjAskState::Searching));
    }

    #[test]
    fn what_the_dj_says_is_as_large_as_it_fits() {
        assert_eq!(speech_size("Ciao, partiamo.", 400.0, 170.0), (SPEECH[0], None));
        let long = "Restiamo sulla dance degli anni ottanta con un brano che conosci bene. ".repeat(3);
        let ((size, _), clamp) = speech_size(&long, 400.0, 170.0);
        assert!(size < 22.0 && clamp.is_none(), "{size} {clamp:?}");
        assert_eq!(speech_size(&long.repeat(4), 300.0, 90.0), (SPEECH[2], Some(4)));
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
        assert_eq!(idle_summary(&dj), "Vibe Energia · Voce Isabella");
        assert_eq!(set_playlist_name(&dj), "Psytify DJ · Notturno #3");
    }
}
