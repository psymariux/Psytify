//! A bare Material icon action (`IconButton` without a container, as the reference design's player uses them): the glyph
//! at `icon` dp in a round `size` dp target (D-017: icon buttons are circles) with the state layer, and the
//! outset keyboard focus ring.

use gpui::{App, ClickEvent, ElementId, Hsla, IntoElement, ParentElement, RenderOnce, Styled, Window};

use super::icons::{Glyph, Icon};
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::tooltip::with_tooltip;
use crate::theme::dp;
use crate::theme::md;

#[derive(IntoElement)]
pub struct Tap {
    id: ElementId,
    glyph: Glyph,
    color: Hsla,
    icon: f32,
    size: f32,
    tip: Option<&'static str>,
    disabled: bool,
    on_click: Option<OnClick>,
}

impl Tap {
    pub fn new(id: impl Into<ElementId>, glyph: Glyph, color: Hsla) -> Self {
        Self {
            id: id.into(),
            glyph,
            color,
            icon: 24.0,
            size: 40.0,
            tip: None,
            disabled: false,
            on_click: None,
        }
    }

    /// Glyph side and target side, in dp.
    pub fn sized(mut self, icon: f32, size: f32) -> Self {
        self.icon = icon;
        self.size = size;
        self
    }

    pub fn tip(mut self, tip: &'static str) -> Self {
        self.tip = Some(tip);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Tap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let wired = wire(&self.id, self.disabled, Preview::Live, window, cx);
        let v = wired.visual;
        let content = gpui::Rgba::from(self.color);
        let content = psytify_design::tokens::color::Rgba::rgb(
            (content.r * 255.0) as u8,
            (content.g * 255.0) as u8,
            (content.b * 255.0) as u8,
        );
        let color = if self.disabled { self.color.opacity(0.38) } else { self.color };
        let radius = psytify_design::identity::shape::ROUND;
        let ring = crate::md::shape::focus_ring(radius, wired.focus.clone());
        let mut target = wired
            .element
            .relative()
            .flex_none()
            .size(dp(self.size))
            .rounded(crate::theme::r(radius))
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(self.glyph, color).size(self.icon))
            .child(ring);
        if v.pressed {
            target = target.bg(md::pressed_layer(content));
        } else if v.hover_t > 0.0 {
            target = target.bg(md::hover_layer(content, v.hover_t));
        }
        let target = with_click(target, if self.disabled { None } else { self.on_click });
        match self.tip {
            Some(tip) => with_tooltip(target, tip, None).into_any_element(),
            None => target.into_any_element(),
        }
    }
}
