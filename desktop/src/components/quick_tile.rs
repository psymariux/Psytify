//! QuickTile (D-050, D-055): a wide neutral tile of the Home's *Riprendi* row, to pick up where one left off in
//! one click. The cover whole at the left edge, the title and what it is beside it, and the groove of a song
//! already heard at the end. A click opens; the round button, shown on hover (or Enter), plays.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div,
};
use psytify_design::tokens::motion::MOTION_LIFT;
use psytify_design::{identity, sprite};
use uuid::Uuid;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::groove::Groove;
use super::icon_button::IconButton;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// The tile's height and its picture's side.
pub const QUICK_H: f32 = 72.0;
pub const QUICK_ART: f32 = QUICK_H;
/// The groove of a song in its tile.
const GROOVE_W: f32 = 48.0;

#[derive(IntoElement)]
pub struct QuickTile {
    id: ElementId,
    art: AnyElement,
    title: SharedString,
    detail: SharedString,
    groove: Option<Uuid>,
    playing: bool,
    on_play: OnClick,
    on_click: OnClick,
    on_menu: Option<OnClick>,
}

impl QuickTile {
    /// `art` is a [`QUICK_ART`] square.
    pub fn new(
        id: impl Into<ElementId>,
        art: impl IntoElement,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        on_play: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            art: art.into_any_element(),
            title: title.into(),
            detail: detail.into(),
            groove: None,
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
        let scheme = md::scheme();
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let wash = if v.pressed { 0.18 } else { 0.06 + 0.05 * v.hover_t };
        let radius = identity::shape::TILE;
        let lift = crate::motion::follow(
            ElementId::from((self.id.clone(), "lift")),
            if self.playing || v.hovered { 1.0 } else { 0.0 },
            MOTION_LIFT,
            window,
            cx,
        );
        let play = self.on_play.clone();
        let button =
            IconButton::new("quick-play", if self.playing { sprite::ICON_PAUSE } else { sprite::ICON_PLAY })
                .primary()
                .size(40.0)
                .glyph_size(18.0)
                .tooltip(if self.playing { "Pausa" } else { "Riproduci" }, None)
                .on_click(move |event, window, cx| play(event, window, cx));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id_type(identity::typography::TRACK_TITLE)
                    .font_weight(crate::theme::geist_weight(600))
                    .text_color(md::c(scheme.on_surface))
                    .truncate()
                    .child(self.title),
            )
            .child(
                div()
                    .id_type(identity::typography::METADATA)
                    .text_color(md::alpha(scheme.on_surface, 0.76))
                    .truncate()
                    .child(self.detail),
            );
        let mut element = wired
            .element
            .relative()
            .flex_1()
            .min_w_0()
            .h(dp(QUICK_H))
            .overflow_hidden()
            .pr(dp(identity::space::S4))
            .flex()
            .items_center()
            .gap(dp(identity::space::S3))
            .rounded(r(radius))
            .bg(md::alpha(scheme.on_surface, wash))
            .child(self.art)
            .child(text);
        if lift < 1.0
            && let Some(track) = self.groove
        {
            let groove = Groove::new(track, GROOVE_W).only_if_heard();
            element = element
                .child(div().absolute().right(dp(identity::space::S4)).opacity(1.0 - lift).child(groove));
        }
        if lift > 0.0 {
            element = element.child(
                div()
                    .flex_none()
                    .relative()
                    .top(dp(8.0 * (1.0 - lift)))
                    .opacity(lift)
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(button),
            );
        }
        let element = element.child(if v.force_ring {
            static_ring(radius)
        } else {
            focus_ring(radius, wired.focus.clone())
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
