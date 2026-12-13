//! QueueRow: the `ROW_H` row of the queue panel. Position (or the equaliser if it is the playing
//! track) | a 42 dp cover at `SOFT` corners, as «Dopo» in the Now panel (D-017) | title and artist |
//! duration; on hover the duration gives way to «Rimuovi». The hover fill is rounded at `SOFT` too.
//! States as in TrackRow: rest, hover, pressed, focus (inner ring). Fixed height, so it suits
//! `uniform_list`: a long queue builds only the visible rows.

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::color::{
    SURFACE_RAISED, SURFACE_SELECTED, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TERTIARY,
};
use psytify_design::tokens::space::{SPACE_2, SPACE_3};
use psytify_design::tokens::type_::{TYPE_ARTIST, TYPE_NUMERIC, TYPE_TRACK_TITLE};

use super::control::{OnClick, Preview, centered, wire, with_click, with_secondary_click};
use super::icon_button::IconButton;
use super::indicators::{Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use super::tile::Cover;
use crate::md::shape::inset_ring;
use crate::theme::{TypeStyle, col, dp, fade};

/// The cover's side (dp): as large as «Dopo»'s, so the queue reads as its continuation.
pub const COVER: f32 = 42.0;

/// Width of the position column.
const INDEX_W: f32 = 24.0;

/// Strings already ready: the view does not format.
#[derive(Clone)]
pub struct QueueRowData {
    /// Posizione nell'ordine di ascolto, da 1.
    pub index: u32,
    pub title: SharedString,
    pub artist: SharedString,
    pub duration: SharedString,
    pub cover_url: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct QueueRow {
    id: ElementId,
    data: QueueRowData,
    current: Option<PlayState>,
    /// Where `Shell` paints the equaliser in place of the row (see `playing_spot`).
    spot: Option<PlayingSpot>,
    preview: Preview,
    on_play: Option<OnClick>,
    on_remove: Option<OnClick>,
    on_menu: Option<OnClick>,
}

impl QueueRow {
    pub fn new(id: impl Into<ElementId>, data: QueueRowData) -> Self {
        Self {
            id: id.into(),
            data,
            current: None,
            spot: None,
            preview: Preview::Live,
            on_play: None,
            on_remove: None,
            on_menu: None,
        }
    }

    /// The row's track is the playing one (it plays, is paused or is loading).
    pub fn current(mut self, state: PlayState) -> Self {
        self.current = Some(state);
        self
    }

    /// As [`QueueRow::current`], but `Shell` paints the equaliser over the panel (cached).
    pub fn current_at(mut self, state: PlayState, spot: &PlayingSpot) -> Self {
        self.current = Some(state);
        self.spot = Some(spot.clone());
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_play(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_remove(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for QueueRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        // The hover tone eases in `MOTION_HOVER`; a press snaps.
        let fill = if v.pressed {
            Some(col(SURFACE_SELECTED))
        } else if v.hover_t > 0.0 {
            Some(fade(SURFACE_RAISED, v.hover_t))
        } else {
            None
        };
        let slot: gpui::AnyElement = match self.current {
            Some(state) => match &self.spot {
                Some(spot) => spot.marker(state).into_any_element(),
                None => Equalizer::new(state).into_any_element(),
            },
            None => div()
                .type_role(TYPE_NUMERIC)
                .text_color(col(TEXT_TERTIARY))
                .child(SharedString::from(self.data.index.to_string()))
                .into_any_element(),
        };
        let id = format!("{:?}", self.id);
        let tail: gpui::AnyElement = match (v.hovered, self.on_remove) {
            (true, Some(handler)) => {
                IconButton::new(SharedString::from(format!("{id}-remove")), sprite::ICON_CLOSE)
                    .tooltip("Rimuovi dalla coda", None)
                    .on_click(move |event, window, cx| {
                        // Removing an entry must not start it.
                        cx.stop_propagation();
                        handler(event, window, cx);
                    })
                    .into_any_element()
            }
            _ => div()
                .type_role(TYPE_NUMERIC)
                .text_color(col(TEXT_TERTIARY))
                .child(self.data.duration)
                .into_any_element(),
        };
        let mut row = wired
            .element
            .rounded(crate::theme::r(identity::shape::SOFT))
            .relative()
            .h(dp(crate::md::ROW_H))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .px(dp(SPACE_3))
            .child(centered(div().w(dp(INDEX_W)).flex_none()).child(slot))
            .child(Cover::new(COVER).url(self.data.cover_url).radius(identity::shape::SOFT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .type_role(TYPE_TRACK_TITLE)
                            .text_color(if self.current.is_some() {
                                crate::theme::md::primary()
                            } else {
                                col(TEXT_PRIMARY)
                            })
                            .truncate()
                            .child(self.data.title),
                    )
                    .child(
                        div()
                            .type_role(TYPE_ARTIST)
                            .text_color(col(TEXT_SECONDARY))
                            .truncate()
                            .child(self.data.artist),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(dp(32.0))
                    .h(dp(32.0))
                    .flex()
                    .items_center()
                    .justify_end()
                    .pr(dp(SPACE_2))
                    .child(tail),
            )
            .child(inset_ring(identity::shape::SOFT, wired.focus.clone(), v.force_ring));
        if let Some(color) = fill {
            row = row.bg(color);
        }
        let row = with_secondary_click(row, self.on_menu);
        with_click(row, self.on_play)
    }
}
