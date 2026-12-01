//! ListRow: a 48 dp row (`crate::md::ROW_H`, `uniform_list`-ready) for what is not a catalogue track row: the
//! library items (playlists, liked songs, saved albums, followed artists), running downloads and the tracks
//! on the device. Grid: optional index | 40 dp art (`ART_ROW`) | title over detail | optional ten-step bar |
//! actions.
//!
//! States as TrackRow: rest, hover (the `SURFACE_RAISED` tone eases in; the index becomes `icon_play`),
//! pressed (`SURFACE_SELECTED`), focus (inner ring), playing (the equalizer instead of the index, lime only
//! while it plays). The detail can be an error (`TEXT_ERROR`). Actions are always visible (cancel a download)
//! or come in on hover, sliding 2 AP from the right with the space kept (rename, remove).

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div,
};
use psytify_design::tokens::size::TRACK_INDEX_W;

use super::badge::{Badge, BadgeKind};
use super::control::{OnClick, Preview, wire, with_click};
use super::icon_button::IconButton;
use super::indicators::{DownloadSteps, Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use super::tile::Cover;
use super::track_row::ROW_THUMB;
use crate::md::icons::{self, Icon};
use crate::theme::dp;
use crate::theme::md::{self, MdText};

/// L'arte a sinistra del testo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowArt {
    /// A cover (the placeholder until it arrives or if there is none).
    Cover(Option<SharedString>),
    /// An artist's photo, in the circle.
    Round(Option<SharedString>),
    /// A sprite on a `GRAPHITE` field (the heart of «Brani che ti piacciono»), tinted `ICON_ACTIVE`.
    Sprite(&'static str),
    /// No art (a ranking of names, where the index is already there).
    None,
}

#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    index: Option<u32>,
    art: RowArt,
    title: SharedString,
    detail: SharedString,
    detail_error: bool,
    /// A label after the title («Nuovo», «Album»).
    badge: Option<(SharedString, BadgeKind)>,
    steps: Option<f32>,
    playing: Option<PlayState>,
    /// Where `Shell` paints the equaliser in place of the row (see `playing_spot`).
    spot: Option<PlayingSpot>,
    selected: bool,
    actions: Vec<IconButton>,
    hover_actions: Vec<IconButton>,
    inset: Option<f32>,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>, art: RowArt, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            index: None,
            art,
            title: title.into(),
            detail: SharedString::default(),
            detail_error: false,
            badge: None,
            steps: None,
            playing: None,
            spot: None,
            selected: false,
            actions: Vec::new(),
            hover_actions: Vec::new(),
            inset: None,
            preview: Preview::Live,
            on_click: None,
        }
    }

    /// The number column (from 1), as in track lists.
    pub fn index(mut self, index: u32) -> Self {
        self.index = Some(index);
        self
    }

    /// The second line, already ready.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = detail.into();
        self
    }

    /// La seconda riga dice un problema: `TEXT_ERROR`.
    pub fn detail_error(mut self, error: bool) -> Self {
        self.detail_error = error;
        self
    }

    /// A label right after the title: a count («Nuovo» in «Novità») or neutral (the kind of
    /// a release in the Home's log).
    pub fn badge(mut self, text: impl Into<SharedString>, kind: BadgeKind) -> Self {
        self.badge = Some((text.into(), kind));
        self
    }

    /// La barra a dieci passi di un download in corso (0..=1).
    pub fn steps(mut self, progress: f32) -> Self {
        self.steps = Some(progress);
        self
    }

    /// The row is the playing track: the equaliser in place of the index.
    pub fn playing(mut self, state: PlayState) -> Self {
        self.playing = Some(state);
        self
    }

    /// Come [`ListRow::playing`], ma l'equalizzatore lo dipinge `Shell` sopra la vista in cache.
    pub fn playing_at(mut self, state: PlayState, spot: &PlayingSpot) -> Self {
        self.playing = Some(state);
        self.spot = Some(spot.clone());
        self
    }

    /// The entry is the open page: `SURFACE_SELECTED` fill.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Un'azione sempre visibile (annulla, riprova).
    pub fn action(mut self, button: IconButton) -> Self {
        self.actions.push(button);
        self
    }

    /// An action that appears only on mouse hover; the space stays.
    pub fn hover_action(mut self, button: IconButton) -> Self {
        self.hover_actions.push(button);
        self
    }

    /// The left padding in dp, for rows inside a flowing column (`components::frame::Flow`).
    pub fn inset(mut self, inset: f32) -> Self {
        self.inset = Some(inset);
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    /// The row's gesture: whoever uses it decides whether a click (open) is enough or a double one (play) is needed.
    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The art of a row, `side` dp: a 4 dp cover, a circle, or a glyph on a tonal tile (the reference design's pinned
/// Favourite / Downloaded rows: `surfaceContainerHighest` with the icon in its colour).
pub fn row_art(art: RowArt, side: f32) -> AnyElement {
    let scheme = md::scheme();
    match art {
        RowArt::Cover(url) => Cover::new(side).url(url).into_any_element(),
        RowArt::Round(url) => Cover::new(side).url(url).circle().into_any_element(),
        RowArt::Sprite(name) => {
            let glyph = icons::for_sprite(name).unwrap_or(icons::MUSIC_NOTE);
            let tint = match name {
                "icon_heart_fill" | "icon_heart" => md::c(psytify_design::m3::color::FAVORITE),
                "icon_download" | "icon_downloaded" => md::c(scheme.primary),
                _ => md::c(scheme.on_surface),
            };
            div()
                .flex_none()
                .size(dp(side))
                .rounded(dp(md::shape::ARTWORK))
                .bg(md::c(scheme.surface_container_highest))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(glyph, tint).size((side * 0.5).clamp(16.0, 32.0)))
                .into_any_element()
        }
        RowArt::None => div().into_any_element(),
    }
}

/// An action that must not also trigger the row's gesture.
fn stop_propagation(button: IconButton) -> AnyElement {
    div()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(button)
        .into_any_element()
}

impl RenderOnce for ListRow {
    /// The reference design's list row: 56 dp, 8 dp state layer, 44 dp art, `titleSmall` over `bodySmall`.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let layer = if v.pressed || self.selected {
            Some(md::alpha(scheme.on_surface, 0.10))
        } else if v.hover_t > 0.0 {
            Some(md::hover_layer(scheme.on_surface, v.hover_t))
        } else {
            None
        };
        let numbered = self.index.is_some() || self.playing.is_some();
        let mut row = wired
            .element
            .relative()
            .h(dp(crate::md::ROW_H))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .rounded(dp(md::shape::CARD))
            .pl(dp(self.inset.unwrap_or(8.0)))
            .pr(dp(8.0));
        if numbered {
            let index: AnyElement = match (self.playing, v.hovered) {
                (Some(state), false) => match &self.spot {
                    Some(spot) => spot.marker(state).into_any_element(),
                    None => Equalizer::new(state).into_any_element(),
                },
                (_, true) => {
                    Icon::new(icons::PLAY_ARROW, md::c(scheme.on_surface)).size(20.0).into_any_element()
                }
                (None, false) => div()
                    .md(md::type_::BODY_MEDIUM)
                    .text_color(md::c(scheme.on_surface_variant))
                    .child(SharedString::from(self.index.unwrap_or_default().to_string()))
                    .into_any_element(),
            };
            row = row.child(
                div().w(dp(TRACK_INDEX_W)).flex_none().flex().items_center().justify_center().child(index),
            );
        }
        let detail_color = if self.detail_error { scheme.error } else { scheme.on_surface_variant };
        let title_color = if self.playing.is_some() { scheme.primary } else { scheme.on_surface };
        if self.art != RowArt::None {
            row = row.child(row_art(self.art, ROW_THUMB));
        }
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(8.0))
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .md(md::type_::TITLE_SMALL)
                                .text_color(md::c(title_color))
                                .truncate()
                                .child(self.title),
                        )
                        .children(self.badge.map(|(text, kind)| Badge::new(text, kind))),
                )
                .child(
                    div()
                        .md(md::type_::BODY_SMALL)
                        .text_color(md::c(detail_color))
                        .truncate()
                        .child(self.detail),
                ),
        );
        if let Some(progress) = self.steps {
            row = row.child(div().flex_none().child(DownloadSteps::new(progress)));
        }
        let t = v.hover_t;
        let hover_actions = self.hover_actions.into_iter().map(|button| {
            if t > 0.0 {
                div().opacity(t).child(stop_propagation(button)).into_any_element()
            } else {
                div().size(dp(40.0)).into_any_element()
            }
        });
        let actions = self.actions.into_iter().map(stop_propagation);
        row = row.child(div().flex().flex_none().items_center().children(actions).children(hover_actions));
        if let Some(layer) = layer {
            row = row.bg(layer);
        }
        with_click(row, self.on_click)
    }
}
