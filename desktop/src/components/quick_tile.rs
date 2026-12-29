//! QuickTile (D-050, D-057): a card of the Home's *Riprendi* row, to pick up where one left off in one click. What it
//! is, is seen before it is read ([`QuickArt`]): the liked songs are a card in the action colour with their heart, a
//! playlist a few sleeves one behind the other, a song its sleeve with the record on its way out. Then the title and
//! what it is, and the play key at the end: always there, because it is what the card is for. A click elsewhere opens;
//! Enter plays.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div,
};
use psytify_design::identity::lacquer::{CARD, LIP, SLEEVE, THROW_CARD};
use psytify_design::{identity, sprite};
use uuid::Uuid;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::groove::Groove;
use super::icon_button::IconButton;
use super::record::SleeveAndRecord;
use super::tile::Cover;
use crate::md::icons::{self, Icon};
use crate::md::lacquer::{Lacquer as _, standing, sun};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp};

/// The tile's height and its sleeve's side.
pub const QUICK_H: f32 = 86.0;
const ART: f32 = 60.0;
/// How far each sleeve of a crate stands out of the one before.
const STEP: f32 = 9.0;

/// What the tile picks up again.
#[derive(Clone, Debug)]
pub enum QuickArt {
    /// The liked songs.
    Heart,
    /// A set of songs, by its first covers.
    Crate(Vec<SharedString>),
    /// A song.
    Record(Option<SharedString>),
}

impl QuickArt {
    fn draw(self) -> AnyElement {
        let planes = md::planes();
        match self {
            Self::Heart => div()
                .flex_none()
                .size(dp(ART))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icons::FAVORITE, md::c(planes.on_mark)).size(46.0))
                .into_any_element(),
            Self::Crate(covers) => {
                let behind = covers.len().clamp(1, 3) - 1;
                let mut stack = div().relative().flex_none().w(dp(ART + STEP * behind as f32)).h(dp(ART));
                for k in (0..=behind).rev() {
                    let own = ART - 7.0 * k as f32;
                    stack = stack.child(
                        div()
                            .absolute()
                            .left(dp(ART + STEP * k as f32 - own))
                            .top(dp((ART - own) / 2.0))
                            .size(dp(own))
                            .rounded(dp(SLEEVE))
                            .shadow(sun(2.0, md::c(planes.lip)))
                            .child(Cover::new(own).url(covers.get(k).cloned()).radius(SLEEVE)),
                    );
                }
                stack.into_any_element()
            }
            Self::Record(cover) => {
                let mut quiet = SleeveAndRecord::new(ART, cover).out(0.30).look(crate::world::look());
                quiet = quiet.shade(md::c(planes.lip));
                quiet.into_any_element()
            }
        }
    }
}
/// The groove of a song in its tile.
const GROOVE_W: f32 = 48.0;

#[derive(IntoElement)]
pub struct QuickTile {
    id: ElementId,
    art: QuickArt,
    title: SharedString,
    detail: SharedString,
    groove: Option<Uuid>,
    /// How much of it was heard (0 to 1), when that is known.
    progress: Option<f32>,
    playing: bool,
    on_play: OnClick,
    on_click: OnClick,
    on_menu: Option<OnClick>,
}

impl QuickTile {
    pub fn new(
        id: impl Into<ElementId>,
        art: QuickArt,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        on_play: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            art,
            title: title.into(),
            detail: detail.into(),
            groove: None,
            progress: None,
            playing: false,
            on_play: std::rc::Rc::new(on_play),
            on_click: std::rc::Rc::new(on_click),
            on_menu: None,
        }
    }

    /// The song whose groove the tile shows at its end, if it was ever heard (D-055).
    pub fn groove(mut self, track: Option<Uuid>) -> Self {
        self.groove = track;
        self
    }

    /// The tile's track is playing: its button pauses.
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for QuickTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (scheme, planes) = (md::scheme(), md::planes());
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let play = self.on_play.clone();
        // The liked songs are a card in the action colour: the words on it are the colour of its glyphs.
        let marked = matches!(self.art, QuickArt::Heart);
        let (ink, soft) = if marked { (planes.on_mark, planes.on_mark) } else { (planes.text, planes.soft) };
        let key =
            IconButton::new("quick-play", if self.playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY });
        let key = if marked { key.primary().table() } else { key.primary() };
        let button = key
            .size(44.0)
            .glyph_size(21.0)
            .tooltip(if self.playing { "Pausa" } else { "Riproduci" }, None)
            .on_click(move |event, window, cx| play(event, window, cx));
        let mut text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id_type(identity::typography::TRACK_TITLE)
                    .text_size(dp(16.0))
                    .font_weight(crate::theme::geist_weight(600))
                    .text_color(md::c(ink))
                    .truncate()
                    .child(self.title),
            )
            .child(
                div()
                    .id_type(identity::typography::SECONDARY_BODY)
                    .text_color(md::c(soft))
                    .truncate()
                    .child(self.detail),
            );
        if let Some(done) = self.progress {
            let line = dp(4.0);
            text = text.child(
                div()
                    .mt(dp(6.0))
                    .w_full()
                    .h(line)
                    .rounded(line)
                    .bg(md::c(scheme.surface_container_highest))
                    .child(div().h_full().w(gpui::relative(done)).rounded(line).bg(md::c(scheme.primary))),
            );
        }
        let layer = if v.pressed { 0.10 } else { 0.05 * v.hover_t };
        let mut element = wired
            .element
            .relative()
            .flex_1()
            .min_w_0()
            .h(dp(QUICK_H))
            .lacquer_card()
            .pl(dp(13.0))
            .pr(dp(14.0))
            .flex()
            .items_center()
            .gap(dp(identity::space::S3))
            .child(self.art.draw())
            .child(text);
        if marked {
            element = element.bg(md::c(planes.mark)).shadow(standing(
                THROW_CARD,
                LIP,
                md::c(planes.mark_lip),
                md::c(planes.shadow),
            ));
        }
        if let Some(track) = self.groove {
            element = element.child(Groove::new(track, GROOVE_W).only_if_heard());
        }
        element = element.child(
            div()
                .flex_none()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(button),
        );
        if layer > 0.0 {
            element = element.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(dp(CARD))
                    .bg(md::alpha(scheme.on_surface, layer)),
            );
        }
        let element = element.child(if v.force_ring {
            static_ring(CARD)
        } else {
            focus_ring(CARD, wired.focus.clone())
        });
        let (open, play) = (self.on_click, self.on_play);
        let element = with_secondary_click(element, self.on_menu);
        with_click(
            element,
            Some(std::rc::Rc::new(move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if event.is_keyboard() { play(event, window, cx) } else { open(event, window, cx) }
            })),
        )
    }
}
