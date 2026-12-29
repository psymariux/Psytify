//! Toggle: a round track with a knob. On, the track takes the action colour and the knob goes to the right: the
//! position says the state even without colour. Pressed, the knob widens under the finger.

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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const TRACK: (f32, f32) = (50.0, 30.0);
        const KNOB: f32 = 22.0;
        const PAD: f32 = 4.0;
        let (scheme, planes) = (md::scheme(), md::planes());
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let knob_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "knob".into());
        let travel = follow(knob_id, if self.on { 1.0 } else { 0.0 }, MOTION_FAST, window, cx);
        let alpha = if self.disabled { 0.45 } else { 1.0 };
        let wide = KNOB + if v.pressed && !self.disabled { 4.0 } else { 0.0 };
        let left = PAD + (TRACK.0 - 2.0 * PAD - wide) * travel;
        let rest =
            md::lerp(scheme.surface_container_high, scheme.surface_container_highest, 0.5 + 0.5 * v.hover_t);
        let track = md::c(md::lerp(rest, planes.mark, travel)).opacity(alpha);
        let knob = md::c(md::lerp(planes.soft, planes.on_mark, travel)).opacity(alpha);
        let switch = div()
            .relative()
            .flex_none()
            .w(dp(TRACK.0))
            .h(dp(TRACK.1))
            .rounded_full()
            .bg(track)
            .child(crate::md::shape::focus_ring(identity::shape::PILL, wired.focus.clone()))
            .child(
                div()
                    .absolute()
                    .left(dp(left))
                    .top(dp((TRACK.1 - KNOB) / 2.0))
                    .w(dp(wide))
                    .h(dp(KNOB))
                    .rounded_full()
                    .bg(knob),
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
