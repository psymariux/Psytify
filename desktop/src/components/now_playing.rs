//! Pieces of the now-playing places (desktop v2 §5), shared by the side panel, the stage and the gallery:
//!
//! - [`UpNextRow`]: a «Prossimo» row, 40 dp cover, title and artist (48 dp tall in the panel, 40 on the stage
//!   strip); the hover tone eases in, a click plays it;
//! - [`MediaSwitch`]: the small Cover / Video switch that sits on a media slot;
//! - [`LyricLines`]: a still run of lyric lines with the current one marked, for the gallery (the live ones
//!   come from `LyricsView`);
//! - [`veil`]: the ordered-dither dissolve over a cover (the clip's veil is painted by `VideoStage`).

use gpui::{
    AnyElement, App, Canvas, ElementId, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div,
};
use psytify_design::tokens::color::{
    STATE_ON, STONE, SURFACE_CANVAS, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TERTIARY,
};
use psytify_design::tokens::space::SPACE_4;
use psytify_design::tokens::type_::TypeRole;

use super::control::{OnClick, Preview, wire, with_click};
use super::tile::Cover;
use crate::md::shape::paint_dither_veil;
use crate::theme::md::{self, MdText};
use crate::theme::{Ap, TypeStyle, col, dp, to_dp};

/// Texts of a «Prossimo» row, ready made.
#[derive(Clone, Debug, PartialEq)]
pub struct UpNext {
    /// Position in the play order (for `PlayAt`).
    pub position: usize,
    pub title: SharedString,
    pub artist: SharedString,
    pub cover_url: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct UpNextRow {
    id: ElementId,
    data: UpNext,
    height: f32,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl UpNextRow {
    pub fn new(id: impl Into<ElementId>, data: UpNext) -> Self {
        Self { id: id.into(), data, height: 48.0, preview: Preview::Live, on_click: None }
    }

    /// The row height in dp (48 in the panel, 40 on the stage strip).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for UpNextRow {
    /// A Material row on immersive screens: 44 dp cover, white `titleSmall`, `#A8A8A8` `bodySmall`.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let wired = wire(&self.id, self.on_click.is_none(), self.preview, window, cx);
        let v = wired.visual;
        let white = psytify_design::m3::color::IMMERSIVE_TITLE;
        let mut row = wired
            .element
            .h(dp(self.height.max(56.0)))
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .px(dp(8.0))
            .rounded(dp(md::shape::CARD))
            .child(Cover::new(44.0).url(self.data.cover_url))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .md(md::type_::TITLE_SMALL)
                            .text_color(md::immersive_title())
                            .truncate()
                            .child(self.data.title),
                    )
                    .child(
                        div()
                            .md(md::type_::BODY_SMALL)
                            .text_color(md::immersive_body())
                            .truncate()
                            .child(self.data.artist),
                    ),
            );
        if v.pressed {
            row = row.bg(md::pressed_layer(white));
        } else if v.hover_t > 0.0 {
            row = row.bg(md::hover_layer(white, v.hover_t));
        }
        with_click(row, self.on_click)
    }
}

/// Called with the face asked for (`true`: the clip).
pub type OnToggle = std::rc::Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The Cover / Video switch on a media slot: two caption segments, the chosen one raised.
#[derive(IntoElement)]
pub struct MediaSwitch {
    id: SharedString,
    video: bool,
    on_toggle: Option<OnToggle>,
}

impl MediaSwitch {
    pub fn new(id: impl Into<SharedString>, video: bool) -> Self {
        Self { id: id.into(), video, on_toggle: None }
    }

    /// Called with the face asked for (`true`: the clip).
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for MediaSwitch {
    /// A small Material segmented pill over the art: the chosen face filled white.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let segment = |label: &'static str, video: bool, window: &mut Window, cx: &mut App| {
            let id = ElementId::Name(format!("{}-{label}", self.id).into());
            let chosen = self.video == video;
            let wired = wire(&id, chosen, Preview::Live, window, cx);
            let mut element = wired
                .element
                .h(dp(28.0))
                .px(dp(12.0))
                .flex()
                .items_center()
                .rounded_full()
                .md_sized(md::type_::LABEL_SMALL, 12.0)
                .text_color(md::c(if chosen { scheme.surface } else { scheme.on_surface }))
                .child(label);
            if chosen {
                element = element.bg(md::c(scheme.on_surface));
            } else if wired.visual.hover_t > 0.0 {
                element = element.bg(md::hover_layer(scheme.on_surface, wired.visual.hover_t));
            }
            match self.on_toggle.clone() {
                Some(handler) if !chosen => {
                    element.on_click(move |_, window, cx| handler(video, window, cx)).into_any_element()
                }
                _ => element.into_any_element(),
            }
        };
        let cover = segment("Cover", false, window, cx);
        let video = segment("Video", true, window, cx);
        div().flex().p(dp(2.0)).rounded_full().bg(gpui::black().opacity(0.55)).child(cover).child(video)
    }
}

/// A still run of lyric lines (the gallery): the current one in `TEXT_PRIMARY` with the cursor, the others
/// `TEXT_SECONDARY`.
#[derive(IntoElement)]
pub struct LyricLines {
    lines: Vec<SharedString>,
    current: Option<usize>,
    playing: bool,
    role: TypeRole,
    gap: f32,
}

impl LyricLines {
    pub fn new(lines: Vec<SharedString>, current: Option<usize>, role: TypeRole) -> Self {
        Self { lines, current, playing: true, role, gap: SPACE_4 }
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
}

impl RenderOnce for LyricLines {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let ap = Ap::of(window);
        let role = self.role;
        div().flex().flex_col().gap(dp(self.gap)).children(self.lines.into_iter().enumerate().map(
            |(ix, line)| {
                let current = self.current == Some(ix);
                let past = self.current.is_some_and(|now| ix < now);
                let color = if current {
                    TEXT_PRIMARY
                } else if past {
                    TEXT_TERTIARY
                } else {
                    TEXT_SECONDARY
                };
                let cursor: Option<AnyElement> = current.then(|| {
                    div()
                        .absolute()
                        .left_0()
                        .top(dp((role.line_height - to_dp(ap.n(3))) / 2.0))
                        .w(ap.n(2))
                        .h(ap.n(3))
                        .bg(col(if self.playing { STATE_ON } else { STONE }))
                        .into_any_element()
                });
                div()
                    .relative()
                    .pl(dp(SPACE_4))
                    .children(cursor)
                    .child(div().type_role(role).text_color(col(color)).child(line))
            },
        ))
    }
}

/// The ordered-dither veil over its parent: `covered` cells of every 4 in `SURFACE_CANVAS` (a dissolve step), with
/// the parent's corners rounded by `radius` dp.
pub fn veil(covered: u8, radius: f32) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            paint_dither_veil(window, bounds, Ap::of(window), covered, col(SURFACE_CANVAS), dp(radius))
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
