//! Indicatori di stato fatti di sprite: Equalizer (riproduzione), LoadingIndicator (attesa e
//! scheletri) e DownloadIndicator (stato del download di un brano).

use gpui::{
    App, Bounds, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels,
    RenderOnce, SharedString, Styled, Window, canvas, div, point, px,
};
use psytify_design::identity;
use psytify_design::tokens::color::TEXT_TERTIARY;
use psytify_design::tokens::type_::TYPE_META;

use super::control::{Preview, wire};
use super::tooltip::with_tooltip;
use crate::md::anim::MotionClock;
use crate::md::icons::{self, Icon};
use crate::theme::{TypeStyle, col, dp, md, r};

/// State of the equaliser of a row or a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    Playing,
    Paused,
    Buffering,
}

/// `eq` lime animato in riproduzione, `eq_rest` `STONE` in pausa, `loader` in caricamento.
/// At most one animated per list: the caller decides.
#[derive(IntoElement)]
pub struct Equalizer {
    state: PlayState,
}

impl Equalizer {
    pub fn new(state: PlayState) -> Self {
        Self { state }
    }
}

impl RenderOnce for Equalizer {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        crate::md::progress::Bars::new(self.state)
    }
}

/// Waiting: a 12 AP `loader` (showing it only after 300 ms is the caller's job) or a skeleton.
#[derive(IntoElement)]
pub struct LoadingIndicator {
    caption: Option<SharedString>,
}

impl LoadingIndicator {
    pub fn new() -> Self {
        Self { caption: None }
    }

    /// Riga `TYPE_META` accanto al loader (caricamenti lunghi, oltre 2 s).
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
}

impl Default for LoadingIndicator {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for LoadingIndicator {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(dp(psytify_design::tokens::space::SPACE_3))
            .child(crate::md::progress::Spinner::new())
            .children(
                self.caption.map(|c| div().type_role(TYPE_META).text_color(col(TEXT_TERTIARY)).child(c)),
            )
    }
}

/// The place of something on its way, as large as it will be: a tint of the ink that breathes slowly. Still with reduced
/// motion.
#[derive(IntoElement)]
pub struct Skeleton {
    w: f32,
    h: f32,
}

impl Skeleton {
    pub fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// How long a breath takes, and how often it is redrawn, in ms.
const BREATH_MS: u64 = 1800;
const BREATH_STEP_MS: u64 = 50;

/// How strong the tint is at `elapsed_ms`, from 0.45 to 1. Pure.
fn breath(elapsed_ms: u64) -> f32 {
    let turn = (elapsed_ms % BREATH_MS) as f32 / BREATH_MS as f32 * std::f32::consts::TAU;
    0.725 + 0.275 * turn.cos()
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let clock = cx.try_global::<MotionClock>().filter(|clock| !clock.reduce_motion());
        let strength = clock.map(|clock| breath(clock.elapsed_ms()));
        if strength.is_some() {
            crate::md::anim::request_refresh(window, cx, BREATH_STEP_MS);
        }
        // A line of text is as round as a line; anything larger has a sleeve's corners.
        let radius = if self.h <= 16.0 { self.h / 2.0 } else { psytify_design::identity::lacquer::SLEEVE };
        div()
            .flex_none()
            .w(dp(self.w))
            .h(dp(self.h))
            .rounded(dp(radius))
            .bg(md::c(md::scheme().surface_container_high))
            .opacity(strength.unwrap_or(1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DownloadState {
    Available,
    /// The track cannot be downloaded: nothing drawn, space kept.
    NotDownloadable,
    Queued,
    /// Avanzamento 0..=1.
    Downloading(f32),
    Done,
    Error,
    /// In the index, but the file is missing or changed: it is downloaded again (error tint).
    Lost,
}

#[derive(IntoElement)]
pub struct DownloadIndicator {
    id: ElementId,
    state: DownloadState,
}

impl DownloadIndicator {
    pub fn new(id: impl Into<ElementId>, state: DownloadState) -> Self {
        Self { id: id.into(), state }
    }
}

/// Paints a crisp circular progress ring (track + arc) inside `bounds`.
fn paint_download_ring(
    bounds: Bounds<Pixels>,
    progress: f32,
    track_color: Hsla,
    arc_color: Hsla,
    window: &mut Window,
) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let stroke = (side / 9.0).max(1.75);
    let radius = (side - stroke) / 2.0;
    if radius <= 0.0 {
        return;
    }
    let (cx0, cy0) = (
        f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0,
        f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0,
    );
    let at = |deg: f32| {
        let rad = deg.to_radians();
        point(px(cx0 + radius * rad.cos()), px(cy0 + radius * rad.sin()))
    };
    // Full track ring drawn as two 180° arcs so start != end.
    for (start, end) in [(-90.0_f32, 90.0_f32), (90.0_f32, 270.0_f32)] {
        let mut track = PathBuilder::stroke(px(stroke));
        track.move_to(at(start));
        track.arc_to(point(px(radius), px(radius)), px(0.0), false, true, at(end));
        if let Ok(path) = track.build() {
            window.paint_path(path, track_color);
        }
    }
    let sweep = (progress.clamp(0.0, 1.0) * 360.0).clamp(28.0, 359.5);
    let mut arc = PathBuilder::stroke(px(stroke));
    arc.move_to(at(-90.0));
    arc.arc_to(point(px(radius), px(radius)), px(0.0), sweep > 180.0, true, at(-90.0 + sweep));
    if let Ok(path) = arc.build() {
        window.paint_path(path, arc_color);
    }
}

impl RenderOnce for DownloadIndicator {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if matches!(self.state, DownloadState::NotDownloadable) {
            return div().id(self.id).w(dp(24.0)).h(dp(24.0)).into_any_element();
        }
        let scheme = md::scheme();
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let hovered = v.hovered || v.pressed;
        let mut slot = wired
            .element
            .w(dp(24.0))
            .h(dp(24.0))
            .rounded(r(identity::shape::ROUND))
            .flex()
            .items_center()
            .justify_center();
        if v.pressed {
            slot = slot.bg(md::c(scheme.surface_container_highest));
        } else if v.hover_t > 0.0 {
            slot = slot.bg(md::alpha(scheme.surface_container_high, v.hover_t));
        }

        let (content, tip): (gpui::AnyElement, &'static str) = match self.state {
            DownloadState::Available | DownloadState::NotDownloadable => {
                let tint = md::c(md::lerp(scheme.on_surface_variant, scheme.on_surface, v.hover_t));
                (Icon::new(icons::DOWNLOAD, tint).size(18.0).into_any_element(), "Scarica")
            }
            DownloadState::Queued => {
                let inner = if hovered {
                    Icon::new(icons::CLOSE, md::c(scheme.on_surface)).size(16.0).into_any_element()
                } else {
                    let track = md::c(scheme.outline_variant);
                    let arc = md::c(scheme.on_surface_variant);
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| paint_download_ring(bounds, 0.22, track, arc, window),
                    )
                    .size(dp(18.0))
                    .flex_none()
                    .into_any_element()
                };
                (inner, "Annulla download")
            }
            DownloadState::Downloading(progress) => {
                let inner = if hovered {
                    Icon::new(icons::CLOSE, md::c(scheme.on_surface)).size(16.0).into_any_element()
                } else {
                    let track = md::c(scheme.outline_variant);
                    let arc = md::primary();
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            paint_download_ring(bounds, progress, track, arc, window)
                        },
                    )
                    .size(dp(18.0))
                    .flex_none()
                    .into_any_element()
                };
                (inner, "Annulla download")
            }
            DownloadState::Done => {
                let inner = if hovered {
                    Icon::new(icons::DELETE, md::c(scheme.error)).size(18.0).into_any_element()
                } else {
                    Icon::new(icons::DOWNLOAD_FOR_OFFLINE, md::c(scheme.on_surface))
                        .size(18.0)
                        .into_any_element()
                };
                (inner, "Scaricato · clicca per rimuovere")
            }
            DownloadState::Error => (
                Icon::new(icons::DOWNLOAD, md::c(scheme.error)).size(18.0).into_any_element(),
                "Download non riuscito · clicca per riprovare",
            ),
            DownloadState::Lost => (
                Icon::new(icons::DOWNLOAD, md::c(scheme.error)).size(18.0).into_any_element(),
                "File mancante · clicca per scaricare di nuovo",
            ),
        };
        with_tooltip(slot.child(content), tip, None).into_any_element()
    }
}

/// Download progress bar in 10 steps (each step 1 AP, `WARM_WHITE` on `IRON`).
#[derive(IntoElement)]
pub struct DownloadSteps {
    progress: f32,
}

impl DownloadSteps {
    pub fn new(progress: f32) -> Self {
        Self { progress: progress.clamp(0.0, 1.0) }
    }
}

impl RenderOnce for DownloadSteps {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let ap = crate::theme::Ap::of(window);
        let lit = (self.progress * 10.0).floor() as u32;
        div().flex().gap(ap.one()).children((0..10).map(move |i| {
            let color = if i < lit {
                psytify_design::tokens::color::WARM_WHITE
            } else {
                psytify_design::tokens::color::IRON
            };
            div().w(ap.n(2)).h(ap.n(2)).bg(col(color))
        }))
    }
}
