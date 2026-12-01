//! Tooltip: name and shortcut of a control. `SURFACE_RAISED`, 1 AP `LINE_STRONG` border, notch 1,
//! `TYPE_META` text. Appears after `TOOLTIP_DELAY_MS` without moving: opacity only, in `MOTION_FAST`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Global, IntoElement, ParentElement, Pixels, Point, Render,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
};
use psytify_design::tokens::color::{LINE_STRONG, SURFACE_RAISED, TEXT_PRIMARY, TEXT_TERTIARY};
use psytify_design::tokens::motion::{MOTION_BASE, MOTION_FAST, TOOLTIP_DELAY_MS};
use psytify_design::tokens::shape::NOTCH_1;
use psytify_design::tokens::size::TOOLTIP_MAX_W;
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_4};
use psytify_design::tokens::type_::TYPE_META;

use crate::md::shape::notch_box;
use crate::motion::Appear;
use crate::theme::{Ap, TypeStyle, col, dp};

/// The tooltip box (without placement): used by the tooltip view, the gallery and
/// the time preview on the seek bar.
#[derive(IntoElement)]
pub struct TooltipBox {
    text: SharedString,
    shortcut: Option<SharedString>,
}

impl TooltipBox {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), shortcut: None }
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

impl RenderOnce for TooltipBox {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let _ = Ap::of(window);
        div()
            .relative()
            .flex()
            .items_center()
            .gap(dp(SPACE_4))
            .max_w(dp(TOOLTIP_MAX_W))
            .px(dp(SPACE_3))
            .py(dp(SPACE_2))
            .type_role(TYPE_META)
            .child(notch_box(NOTCH_1, Some(col(SURFACE_RAISED)), Some(col(LINE_STRONG))))
            .child(div().relative().text_color(col(TEXT_PRIMARY)).child(self.text))
            .children(self.shortcut.map(|keys| div().relative().text_color(col(TEXT_TERTIARY)).child(keys)))
    }
}

/// Tooltip view that GPUI shows above the rest, near the pointer.
pub struct TooltipView {
    text: SharedString,
    shortcut: Option<SharedString>,
    /// Where the tooltip was last drawn, for the exit that plays after it is dropped.
    origin: Rc<Cell<Option<Point<Pixels>>>>,
}

/// A tooltip that has just gone: it fades out where it was (`MOTION_BASE`), drawn by `Shell` through [`ghost`].
struct Ghost {
    text: SharedString,
    shortcut: Option<SharedString>,
    origin: Point<Pixels>,
    left: Instant,
}

#[derive(Default)]
struct TooltipGhost(Option<Ghost>);

impl Global for TooltipGhost {}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // A margin keeps the tooltip 4 dp below the pointer, as the guidelines say.
        let mut tip = TooltipBox::new(self.text.clone());
        if let Some(keys) = &self.shortcut {
            tip = tip.shortcut(keys.clone());
        }
        let origin = self.origin.clone();
        div()
            .relative()
            .pt(dp(SPACE_2))
            .child(
                canvas(move |bounds, _, _| origin.set(Some(bounds.origin)), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(Appear::new("tooltip", MOTION_FAST, 0, tip))
    }
}

/// The exit of the tooltip that just closed, to draw above everything (`None` at rest). Asks for frames only
/// while it fades; a cut with reduced motion.
pub fn ghost(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let ms = crate::motion::duration(MOTION_BASE, cx);
    let state = cx.try_global::<TooltipGhost>()?;
    let ghost = state.0.as_ref()?;
    let elapsed = Instant::now().saturating_duration_since(ghost.left).as_secs_f32() * 1000.0;
    if ms == 0 || elapsed >= ms as f32 {
        cx.global_mut::<TooltipGhost>().0 = None;
        return None;
    }
    crate::motion::keep_running(window, true);
    let mut tip = TooltipBox::new(ghost.text.clone());
    if let Some(keys) = &ghost.shortcut {
        tip = tip.shortcut(keys.clone());
    }
    let fade = Appear::new("tooltip-exit", MOTION_BASE, 0, div().pt(dp(SPACE_2)).child(tip))
        .exiting(elapsed / ms as f32);
    Some(div().absolute().left(ghost.origin.x).top(ghost.origin.y).child(fade).into_any_element())
}

/// Tooltip builder for `.tooltip(...)`.
pub fn tooltip(
    text: impl Into<SharedString>,
    shortcut: Option<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        // A tooltip that shows replaces any one still fading.
        cx.default_global::<TooltipGhost>().0 = None;
        let origin = Rc::new(Cell::new(None));
        let view = cx.new(|_| TooltipView {
            text: text.clone(),
            shortcut: shortcut.clone(),
            origin: Rc::clone(&origin),
        });
        let (text, shortcut) = (text.clone(), shortcut.clone());
        cx.observe_release(&view, move |_, cx| {
            if let Some(origin) = origin.get() {
                cx.default_global::<TooltipGhost>().0 = Some(Ghost {
                    text: text.clone(),
                    shortcut: shortcut.clone(),
                    origin,
                    left: Instant::now(),
                });
                cx.refresh_windows();
            }
        })
        .detach();
        view.into()
    }
}

/// Ritardo del tooltip.
pub fn delay() -> Duration {
    Duration::from_millis(u64::from(TOOLTIP_DELAY_MS))
}

/// Aggiunge un tooltip a un elemento con id.
pub fn with_tooltip<E: StatefulInteractiveElement>(
    element: E,
    text: impl Into<SharedString>,
    shortcut: Option<SharedString>,
) -> E {
    element.tooltip(tooltip(text, shortcut)).tooltip_show_delay(delay())
}
