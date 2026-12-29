//! The filter chip: a small round key, flat on what it lies on. Chosen, it takes the action colour and a heavier label
//! (a shape and a weight, not a colour alone).

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
};
use psytify_design::identity;

use crate::components::control::{Preview, wire, with_click};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, geist_weight, r};

/// Its height in dp.
pub const CHIP_H: f32 = 34.0;

#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    selected: bool,
    compact: bool,
    disabled: bool,
    preview: Preview,
    on_click: Option<crate::components::control::OnClick>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected: false,
            compact: false,
            disabled: false,
            preview: Preview::Live,
            on_click: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Less air at its sides, for a narrow column.
    pub fn compact(mut self) -> Self {
        self.compact = true;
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

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let (fill, text) = if self.selected {
            (scheme.primary, scheme.on_primary)
        } else {
            let t = if v.pressed { 1.0 } else { v.hover_t };
            (md::lerp(scheme.surface_container_high, scheme.surface_container_highest, t), scheme.on_surface)
        };
        let faint = if self.disabled { 0.5 } else { 1.0 };
        let ring = if v.force_ring {
            static_ring(identity::shape::PILL)
        } else {
            focus_ring(identity::shape::PILL, wired.focus.clone())
        };
        let chip = wired
            .element
            .relative()
            .flex_none()
            .h(dp(CHIP_H))
            .px(dp(if self.compact { 12.0 } else { 15.0 }))
            .rounded(r(identity::shape::PILL))
            .bg(md::c(fill))
            .opacity(faint)
            .flex()
            .items_center()
            .justify_center()
            .text_color(md::c(text))
            .whitespace_nowrap()
            .id_type(identity::typography::SECONDARY_BODY)
            .font_weight(geist_weight(if self.selected { 600 } else { 500 }))
            .child(self.label)
            .child(ring);
        with_click(chip, if self.disabled { None } else { self.on_click })
    }
}
