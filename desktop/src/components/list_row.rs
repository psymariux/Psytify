//! ListRow (D-013): a 44 dp row (`identity::space::ROW_COMPACT`) for what is not a catalogue track row: the
//! library items (playlists, liked songs, saved albums, followed artists), running downloads and the tracks
//! on the device. Grid: optional index | 32 dp art | title over detail | optional ten-step bar |
//! actions.
//!
//! States as TrackRow: rest, hover (the fill eases in; the index becomes the play glyph), pressed and
//! selected (`surface-elevated`), focus (inner ring), playing (accent bars instead of the index). The detail
//! can be an error (`error`). Actions are always visible (cancel a download) or fade in on hover with the
//! space kept (rename, remove).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, StyledImage, Window, div,
};
use psytify_design::identity;
use psytify_design::identity::lacquer::{ROW, SLEEVE};

use super::badge::{Badge, BadgeKind};
use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::icon_button::IconButton;
use super::indicators::{DownloadSteps, Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use super::tile::Cover;
use super::track_row::{INDEX_W, ROW_PAD, corner_of, row_hover_fill, row_rule};
use crate::md::icons::{self, Glyph, Icon};
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, dp};

/// L'arte a sinistra del testo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowArt {
    /// A cover (the placeholder until it arrives or if there is none).
    Cover(Option<SharedString>),
    /// An artist's photo, in the circle.
    Round(Option<SharedString>),
    /// A sprite on a `GRAPHITE` field (the heart of «Brani che ti piacciono»), tinted `ICON_ACTIVE`.
    Sprite(&'static str),
    /// A sprite cut out of a solid accent tile: *Brani che ti piacciono*, as on its own page (D-049).
    Accent(&'static str),
    /// The DJ's own picture.
    Dj,
    /// A monochrome glyph or brand mark on a `surface-container-highest` tile.
    Glyph(Glyph),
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
    /// The Moonlit row (D-017): taller, no hairline, a rounded hover fill, softer art.
    soft: bool,
    preview: Preview,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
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
            soft: false,
            preview: Preview::Live,
            on_click: None,
            on_menu: None,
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

    /// The Moonlit row (D-017): as tall as a track row (`ROW`) with 40 dp art at `SOFT` corners, no hairline
    /// under it; spacing and a rounded hover fill separate the rows. Same states and focus ring.
    pub fn soft(mut self) -> Self {
        self.soft = true;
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

    /// The right button: opens the row's context menu where the click was.
    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The DJ's tile is on sand, where the persimmon stands out under any light (index in `WORLDS`).
const DJ_WORLD: usize = 9;

/// The art of a row, `side` dp: a sleeve, a face, a glyph on a tint or on the action colour, Kaki. `name` is whose it is:
/// its initial is printed where there is no picture.
pub fn row_art(art: RowArt, side: f32, name: &SharedString) -> AnyElement {
    let scheme = md::scheme();
    let radius = SLEEVE;
    match art {
        RowArt::Cover(url) => Cover::new(side).url(url).named(name.clone()).radius(radius).into_any_element(),
        RowArt::Round(url) => Cover::new(side).url(url).named(name.clone()).circle().into_any_element(),
        RowArt::Sprite(name) => {
            let glyph = icons::for_sprite(name).unwrap_or(icons::MUSIC_NOTE);
            // One tint for every glyph tile: the palette has no pink and no second accent.
            let tint = md::c(scheme.on_surface);
            div()
                .flex_none()
                .size(dp(side))
                .rounded(dp(radius))
                .bg(md::c(scheme.surface_container_highest))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(glyph, tint).size((side * 0.5).clamp(16.0, 32.0)))
                .into_any_element()
        }
        RowArt::Accent(name) => {
            let glyph = icons::for_sprite(name).unwrap_or(icons::MUSIC_NOTE);
            div()
                .flex_none()
                .size(dp(side))
                .rounded(dp(radius))
                .bg(md::c(scheme.primary))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(glyph, md::c(scheme.on_primary)).size((side * 0.46).clamp(16.0, 72.0)))
                .into_any_element()
        }
        // Kaki in its pool of light.
        RowArt::Dj => {
            let planes = &crate::world::lit_of(DJ_WORLD).planes;
            let light = side * 0.86;
            div()
                .flex_none()
                .relative()
                .size(dp(side))
                .rounded(dp(radius))
                .overflow_hidden()
                .bg(md::c(planes.room))
                .child(
                    div()
                        .absolute()
                        .left(dp((side - light) / 2.0))
                        .top(dp((side - light) / 2.0))
                        .size(dp(light))
                        .rounded_full()
                        .bg(md::c(planes.pool)),
                )
                .child(
                    gpui::img(crate::md::brand::dj_character(false))
                        .absolute()
                        .left(dp(side * 0.10))
                        .top(dp(side * 0.10))
                        .size(dp(side * 0.80))
                        .object_fit(gpui::ObjectFit::Contain),
                )
                .into_any_element()
        }
        RowArt::Glyph(glyph) => {
            let tint = md::c(scheme.on_surface);
            div()
                .flex_none()
                .size(dp(side))
                .rounded(dp(radius))
                .bg(md::c(scheme.surface_container_highest))
                .flex()
                .items_center()
                .justify_center()
                // 22 dp on the 40 dp tile: Spotify's mark is not drawn under 21 px.
                .child(Icon::new(glyph, tint).size((side * 0.55).clamp(16.0, 28.0)))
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
    /// The identity list row (D-013): 44 dp, art 32 dp (`XS`), radius 0, a hairline under the content. Same
    /// states as the track row: hover fill, the index becomes the play glyph, pressed `surface-elevated`,
    /// selected `surface-elevated`, inset focus ring, accent bars while playing.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let fill = if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if self.selected || self.playing.is_some() {
            Some(md::c(scheme.primary_container))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(row_hover_fill(), v.hover_t))
        } else {
            None
        };
        let numbered = self.index.is_some() || self.playing.is_some();
        let row_h = if self.soft { identity::space::ROW } else { identity::space::ROW_COMPACT };
        let mut row = wired
            .element
            .relative()
            .h(dp(row_h))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .pl(dp(self.inset.unwrap_or(ROW_PAD)))
            .pr(dp(ROW_PAD));
        if numbered {
            let index: AnyElement = match (self.playing, v.hovered) {
                (Some(state), false) => match &self.spot {
                    Some(spot) => spot.marker(state).into_any_element(),
                    None => Equalizer::new(state).into_any_element(),
                },
                (_, true) => Icon::new(icons::PLAY_ARROW, md::c(scheme.on_surface))
                    .size(identity::space::ICON_SMALL)
                    .into_any_element(),
                (None, false) => div()
                    .id_type(identity::typography::NUMERIC)
                    .text_color(md::c(scheme.on_surface_variant))
                    .child(SharedString::from(self.index.unwrap_or_default().to_string()))
                    .into_any_element(),
            };
            row =
                row.child(div().w(dp(INDEX_W)).flex_none().flex().items_center().justify_end().child(index));
        }
        if self.art != RowArt::None {
            row = row.child(if self.soft {
                row_art(self.art, SOFT_ART, &self.title)
            } else {
                row_art(self.art, ART, &self.title)
            });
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
                                .id_type(identity::typography::TRACK_TITLE)
                                .text_color(md::c(scheme.on_surface))
                                .truncate()
                                .child(self.title),
                        )
                        .children(self.badge.map(|(text, kind)| Badge::new(text, kind))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(6.0))
                        .min_w_0()
                        // A problem is a 6 dp `error` mark before the text, which stays `text-secondary`: a square,
                        // round in the soft row.
                        .children(self.detail_error.then(|| {
                            div()
                                .flex_none()
                                .size(dp(6.0))
                                .when(self.soft, |mark| mark.rounded(crate::theme::r(identity::shape::ROUND)))
                                .bg(md::c(scheme.error))
                                .into_any_element()
                        }))
                        .child(
                            div()
                                .min_w_0()
                                .id_type(identity::typography::SECONDARY_BODY)
                                .text_color(md::c(scheme.on_surface_variant))
                                .truncate()
                                .child(self.detail),
                        ),
                ),
        );
        if let Some(progress) = self.steps {
            row = row.child(if self.soft {
                soft_progress(progress).into_any_element()
            } else {
                div().flex_none().child(DownloadSteps::new(progress)).into_any_element()
            });
        }
        let t = v.hover_t;
        let hover_actions = self.hover_actions.into_iter().map(|button| {
            if t > 0.0 {
                div().opacity(t).child(stop_propagation(button)).into_any_element()
            } else {
                div().size(dp(identity::space::CONTROL - 4.0)).into_any_element()
            }
        });
        let actions = self.actions.into_iter().map(stop_propagation);
        row = row
            .child(div().flex().flex_none().items_center().children(actions).children(hover_actions))
            .when(!self.soft, |row| row.child(row_rule(window, ROW_PAD)))
            .child(inset_ring(corner_of(self.soft), wired.focus.clone(), v.force_ring));
        if self.soft {
            row = row.rounded(crate::theme::r(ROW));
        }
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        let row = with_secondary_click(row, self.on_menu);
        with_click(row, self.on_click)
    }
}

/// The soft row's progress (D-017): a thin rounded line, as the Home's «Riprendi», in place of the steps.
fn soft_progress(progress: f32) -> gpui::Div {
    let scheme = md::scheme();
    let progress = progress.clamp(0.0, 1.0);
    let line = |width: f32| div().h_full().w(dp(width)).rounded(crate::theme::r(identity::shape::PILL));
    div()
        .flex_none()
        .w(dp(SOFT_PROGRESS_W))
        .h(dp(3.0))
        .rounded(crate::theme::r(identity::shape::PILL))
        .bg(md::alpha(scheme.on_surface, 0.14))
        .child(line(SOFT_PROGRESS_W * progress).bg(md::c(scheme.primary)))
}

/// The width of the soft row's progress line (dp).
const SOFT_PROGRESS_W: f32 = 80.0;

/// The art of a list row: 32 dp.
pub const ART: f32 = 32.0;
/// The art of a soft (Moonlit) list row: 40 dp, as the track row's cover.
pub const SOFT_ART: f32 = 40.0;
