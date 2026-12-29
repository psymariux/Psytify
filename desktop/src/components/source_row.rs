//! SourceRow: the row of a song not yet in the server's catalogue (the official catalogue, Internet Archive, the external
//! sources). Same grid as `TrackRow` (index | cover | title and detail | actions | duration), so the two rows sit in the
//! same list with the durations aligned. A result is not a track until the server imports it: no heart or download, and
//! while the core imports it (`ExternalView::importing`) the index becomes the loader and the tail of the row says
//! «Apro…»; the row does not respond while it lasts (the core ignores a second play anyway). Once it plays it says so as
//! a track does ([`SourceRow::playing`]). In a chart the index is the place, large ([`SourceRow::place`]). A song that no
//! source had a moment ago is faded and says so ([`SourceRow::missing`]): a press tries again.
//! States as in TrackRow: rest, hover, pressed, focus (inner ring).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};
use psytify_design::identity::lacquer::{ROW, SECTION, SLEEVE};
use psytify_design::identity::space;
use psytify_design::identity::typography::{METADATA, NUMERIC, SECONDARY_BODY, TRACK_TITLE};

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::indicators::{Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use super::tile::Cover;
use super::track_row::{DURATION_W, INDEX_W, ROW_PAD, ROW_THUMB, row_hover_fill};
use crate::md::icons::{self, Icon};
use crate::md::shape::inset_ring;
use crate::theme::{DisplayText as _, IdText, dp, md};

/// How long the pointer rests on a row before [`SourceRow::on_rest`] fires: a pointer sweeping a list does not
/// ask the server for every row it crosses.
const REST_DWELL: Duration = Duration::from_millis(80);

/// The pointer has rested on the row.
pub type OnRest = Rc<dyn Fn(&mut App)>;

/// The size of a place in a chart, and the width of its column.
const PLACE: f32 = 26.0;
const PLACE_W: f32 = 40.0;
/// How much of its cover a song keeps when it is not to be found.
const MISSING_COVER: f32 = 0.4;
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
    /// The song is the one playing, and where `Shell` paints its equaliser.
    playing: Option<(PlayState, PlayingSpot)>,
    /// The index is a place in a chart.
    place: bool,
    missing: bool,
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
            playing: None,
            place: false,
            missing: false,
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

    /// The state of the song when it is the one playing: the equaliser in place of the index, as on a track's row.
    pub fn playing(mut self, state: Option<PlayState>, spot: &PlayingSpot) -> Self {
        self.playing = state.map(|state| (state, spot.clone()));
        self
    }

    /// The index is a place in a chart: a numeral as tall as the sleeve allows.
    pub fn place(mut self) -> Self {
        self.place = true;
        self
    }

    /// No source had the song a moment ago (`ExternalView::is_missing`).
    pub fn missing(mut self, missing: bool) -> Self {
        self.missing = missing;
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
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        // The hover tone eases in, as on `TrackRow`; the press is solid at once.
        let fill = if v.pressed && !self.busy {
            Some(md::c(scheme.surface_container_highest))
        } else if self.playing.is_some() {
            Some(md::c(scheme.primary_container))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(row_hover_fill(), v.hover_t))
        } else {
            None
        };
        // Not to be found now: the whole row steps back, still readable.
        let missing = self.missing && !self.busy && self.playing.is_none();
        let soft = md::c(scheme.on_surface_variant);
        let ink = if missing { soft } else { md::c(scheme.on_surface) };
        // The index: the number, the loader (the song is coming in), the equaliser (it plays) or the play sign (hover).
        let index: gpui::AnyElement = if self.busy {
            Equalizer::new(PlayState::Buffering).into_any_element()
        } else if let Some((state, spot)) = &self.playing {
            spot.marker(*state).into_any_element()
        } else if v.hovered {
            Icon::new(icons::PLAY_ARROW, ink).size(space::ICON_SMALL).into_any_element()
        } else {
            let number = SharedString::from(self.data.index.to_string());
            if self.place {
                div().display(SECTION.at(PLACE)).text_color(ink).child(number).into_any_element()
            } else {
                div().id_type(NUMERIC).text_color(soft).child(number).into_any_element()
            }
        };
        let slot = div().flex_none().flex().items_center();
        let slot =
            if self.place { slot.w(dp(PLACE_W)).justify_center() } else { slot.w(dp(INDEX_W)).justify_end() };
        let tail = div().w(dp(TAIL_W)).flex_none().flex().items_center().justify_end();
        // A chart's row has no keys to line up with: its tail is there only while there is something to say.
        let tail = if self.busy {
            Some(tail.child(div().id_type(METADATA).text_color(soft).child("Apro…")))
        } else if missing {
            Some(tail.child(div().id_type(METADATA).text_color(soft).child("Ora non c'è")))
        } else {
            (!self.place).then_some(tail)
        };
        let mut row = wired
            .element
            .rounded(crate::theme::r(ROW))
            .relative()
            .h(dp(crate::md::ROW_H))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .px(dp(ROW_PAD))
            .child(slot.child(index))
            .child(div().opacity(if missing { MISSING_COVER } else { 1.0 }).child(
                Cover::new(ROW_THUMB).url(self.data.cover_url).named(self.data.title.clone()).radius(SLEEVE),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().id_type(TRACK_TITLE).text_color(ink).truncate().child(self.data.title))
                    .child(div().id_type(SECONDARY_BODY).text_color(soft).truncate().child(self.data.detail)),
            )
            .children(tail)
            .child(
                div()
                    .w(dp(DURATION_W))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .id_type(NUMERIC)
                    .text_color(soft)
                    .child(self.data.duration),
            )
            .child(inset_ring(ROW, wired.focus.clone(), v.force_ring));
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
