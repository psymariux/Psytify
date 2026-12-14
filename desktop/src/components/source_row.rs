//! SourceRow: 48 dp row of a result not yet in the server's catalogue (the
//! official catalogue, Internet Archive, the external sources). Same grid as `TrackRow` (index | cover |
//! title and detail | actions | duration), so the two rows sit in the same list with the durations
//! aligned. A result is not a track until the server imports it: no heart or download, and
//! while the core imports it (`ExternalView::importing`) the index becomes the loader and the queue of the
//! row says «Apro…»; the row does not respond while it lasts (the core ignores a second play anyway).
//! States as in TrackRow: rest, hover, pressed, focus (inner ring).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};
use psytify_design::tokens::color::{
    ICON_ACTIVE, SURFACE_RAISED, SURFACE_SELECTED, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TERTIARY,
};
use psytify_design::tokens::size::{TRACK_INDEX_W, cover::COVER_XS};
use psytify_design::tokens::space::{SPACE_3, SPACE_4};
use psytify_design::tokens::type_::{TYPE_ARTIST, TYPE_META, TYPE_NUMERIC, TYPE_TRACK_TITLE};

use super::control::{OnClick, Preview, centered, wire, with_click, with_secondary_click};
use super::indicators::{Equalizer, PlayState};
use super::tile::Cover;
use crate::md::shape::inset_ring;
use crate::theme::{TypeStyle, col, dp, fade};

/// How long the pointer rests on a row before [`SourceRow::on_rest`] fires: a pointer sweeping a list does not
/// ask the server for every row it crosses.
const REST_DWELL: Duration = Duration::from_millis(250);

/// The pointer has rested on the row.
pub type OnRest = Rc<dyn Fn(&mut App)>;

/// Width of the row's tail: how much the heart, download and «Altro» take in `TrackRow` (3 x 32 dp).
const TAIL_W: f32 = 96.0;

/// Strings already ready: the view does not format.
#[derive(Clone)]
pub struct SourceData {
    /// Position in the section, from 1.
    pub index: u32,
    pub title: SharedString,
    /// Artist (and source, if not the official catalogue), creator and licence for Archive.
    pub detail: SharedString,
    /// Empty if the source does not declare the duration.
    pub duration: SharedString,
    pub cover_url: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct SourceRow {
    id: ElementId,
    data: SourceData,
    busy: bool,
    preview: Preview,
    on_click: Option<OnClick>,
    on_rest: Option<OnRest>,
    on_menu: Option<OnClick>,
}

impl SourceRow {
    pub fn new(id: impl Into<ElementId>, data: SourceData) -> Self {
        Self {
            id: id.into(),
            data,
            busy: false,
            preview: Preview::Live,
            on_click: None,
            on_rest: None,
            on_menu: None,
        }
    }

    /// The right button: the page opens the result's track menu where the click was.
    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }

    /// Fires once the pointer has rested on the row for [`REST_DWELL`]: the page resolves the result ahead of
    /// a press (`ExternalCmd::Prefetch`), so the press plays at once.
    pub fn on_rest(mut self, handler: impl Fn(&mut App) + 'static) -> Self {
        self.on_rest = Some(Rc::new(handler));
        self
    }

    /// The server is importing this result: loader in place of the index, «Apro…», no click.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    /// A click or Enter (as `TrackRow`): imports and plays.
    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for SourceRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        // The hover tone eases in, as on `TrackRow`; the press is solid at once.
        let fill = if v.pressed && !self.busy {
            Some(col(SURFACE_SELECTED))
        } else if v.hover_t > 0.0 {
            Some(fade(SURFACE_RAISED, v.hover_t))
        } else {
            None
        };
        // Colonna indice: numero, play (hover), loader (importazione in corso).
        let index: gpui::AnyElement = if self.busy {
            Equalizer::new(PlayState::Buffering).into_any_element()
        } else if v.hovered {
            crate::md::icons::Icon::new(crate::md::icons::PLAY_ARROW, col(ICON_ACTIVE)).into_any_element()
        } else {
            div()
                .type_role(TYPE_NUMERIC)
                .text_color(col(TEXT_TERTIARY))
                .child(SharedString::from(self.data.index.to_string()))
                .into_any_element()
        };
        let tail = div().w(dp(TAIL_W)).flex_none().flex().items_center().justify_end();
        let tail = if self.busy {
            tail.child(div().type_role(TYPE_META).text_color(col(TEXT_TERTIARY)).child("Apro…"))
        } else {
            tail
        };
        let mut row = wired
            .element
            .relative()
            .h(dp(crate::md::ROW_H))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .px(dp(SPACE_3))
            .child(centered(div().w(dp(TRACK_INDEX_W)).flex_none()).child(index))
            .child(Cover::new(COVER_XS).url(self.data.cover_url))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .type_role(TYPE_TRACK_TITLE)
                            .text_color(col(TEXT_PRIMARY))
                            .truncate()
                            .child(self.data.title),
                    )
                    .child(
                        div()
                            .type_role(TYPE_ARTIST)
                            .text_color(col(TEXT_SECONDARY))
                            .truncate()
                            .child(self.data.detail),
                    ),
            )
            .child(tail)
            .child(
                div()
                    .w(dp(48.0))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .pr(dp(SPACE_4 - 8.0))
                    .type_role(TYPE_NUMERIC)
                    .text_color(col(TEXT_TERTIARY))
                    .child(self.data.duration),
            )
            .child(inset_ring(0.0, wired.focus.clone(), v.force_ring));
        if let Some(color) = fill {
            row = row.bg(color);
        }
        let row = with_secondary_click(row, if self.busy { None } else { self.on_menu });
        let row = with_click(row, if self.busy { None } else { self.on_click });
        let Some(on_rest) = self.on_rest.filter(|_| !self.busy) else { return row.into_any_element() };
        // The row's own hover is `wire`'s: the rest is watched on a wrapper. Each hover change moves the
        // counter, so a timer started by an earlier hover finds it changed and does nothing.
        let rest_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "rest".into());
        let rest = window.use_keyed_state(rest_id.clone(), cx, |_, _| 0u64);
        div()
            .id(rest_id)
            .w_full()
            .on_hover(move |hovered, _, cx| {
                let token = rest.update(cx, |n, _| {
                    *n += 1;
                    *n
                });
                if !*hovered {
                    return;
                }
                let (rest, on_rest) = (rest.clone(), on_rest.clone());
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(REST_DWELL).await;
                    cx.update(|cx| {
                        if *rest.read(cx) == token {
                            on_rest(cx);
                        }
                    });
                })
                .detach();
            })
            .child(row)
            .into_any_element()
    }
}
