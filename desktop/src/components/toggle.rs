//! Toggle (interruttore): binario 16 x 8 AP con bordo di 1 AP, pomello quadrato 6 x 6 AP rientrato
//! di 1 AP. Spento: bordo `CONTROL_BORDER`, pomello `STONE` a sinistra. Acceso: bordo e pomello
//! `LIME`, knob on the right (the position says the state even without colour).

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity;
use psytify_design::tokens::motion::MOTION_FAST;

use super::control::{OnClick, Preview, wire, with_click};
use crate::motion::follow;
use crate::theme::dp;
use crate::theme::md::{self, MdText};

#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    on: bool,
    label: Option<SharedString>,
    description: Option<SharedString>,
    disabled: bool,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl Toggle {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self {
            id: id.into(),
            on,
            label: None,
            description: None,
            disabled: false,
            preview: Preview::Live,
            on_click: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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

impl RenderOnce for Toggle {
    /// The Material 3 switch: a 52 x 32 track, `primary` with a 24 dp `onPrimary` thumb when on, an `outline`
    /// border and a 16 dp `outline` thumb when off; the thumb slides in `MOTION_FAST`.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let knob_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "knob".into());
        let travel = follow(knob_id, if self.on { 1.0 } else { 0.0 }, MOTION_FAST, window, cx);
        let knob = 16.0 + 8.0 * travel + if v.pressed { 4.0 } else { 0.0 };
        let left = 8.0 + (28.0 - 8.0) * travel - (knob - 16.0) / 2.0;
        let alpha = if self.disabled { 0.38 } else { 1.0 };
        let (track, border, thumb) = if self.on {
            (md::alpha(scheme.primary, alpha), None, md::alpha(scheme.on_primary, alpha))
        } else {
            (
                md::alpha(scheme.surface_container_highest, alpha),
                Some(md::alpha(scheme.outline, alpha)),
                md::alpha(if v.hovered { scheme.on_surface_variant } else { scheme.outline }, alpha),
            )
        };
        let mut switch = div().relative().flex_none().w(dp(52.0)).h(dp(32.0)).rounded_full().bg(track);
        if let Some(border) = border {
            switch = switch.border_2().border_color(border);
        }
        // The keyboard focus ring around the track (a pill), so Tab shows where it is.
        let switch =
            switch.child(crate::md::shape::focus_ring(identity::shape::PILL, wired.focus.clone())).child(
                div()
                    .absolute()
                    .left(dp(left - if self.on { 0.0 } else { 2.0 }))
                    .top(dp((32.0 - knob) / 2.0 - if self.on { 0.0 } else { 2.0 }))
                    .size(dp(knob))
                    .rounded_full()
                    .bg(thumb),
            );
        let bare = self.label.is_none() && self.description.is_none();
        let mut text = div().flex_1().min_w_0().flex().flex_col();
        if let Some(label) = self.label {
            let c = if self.disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) };
            text = text.child(div().md(md::type_::BODY_LARGE).text_size(dp(15.0)).text_color(c).child(label));
        }
        if let Some(description) = self.description {
            text =
                text.child(div().md(md::type_::BODY_SMALL).text_color(md::body_color()).child(description));
        }
        let row = if bare {
            wired.element.min_h(dp(32.0)).flex().items_center().child(switch)
        } else {
            wired.element.min_h(dp(32.0)).flex().items_center().gap(dp(16.0)).child(text).child(switch)
        };
        with_click(row, if self.disabled { None } else { self.on_click })
    }
}
