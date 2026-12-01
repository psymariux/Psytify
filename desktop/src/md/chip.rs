//! The reference design's filter chip (`ui/component/ChipGroup.kt`: `Chip`): fully rounded, an `outlineVariant` border
//! at rest, `primary` fill with `onPrimary` text when selected (no check icon, as the reference design dropped it), a
//! soft state layer on hover. 32 dp, or the 28 dp compact chip of dense panels (12 sp label).

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};

use crate::components::control::{Preview, wire, with_click};
use crate::theme::dp;
use crate::theme::md::{self, MdText};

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

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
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
            (Some(md::c(scheme.primary)), md::c(scheme.on_primary))
        } else if self.disabled {
            (None, md::alpha(scheme.on_surface, 0.38))
        } else {
            (None, md::c(scheme.on_surface_variant))
        };
        let mut chip = wired
            .element
            .relative()
            .flex_none()
            .h(dp(if self.compact { 28.0 } else { 32.0 }))
            .px(dp(if self.compact { 12.0 } else { 16.0 }))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(text)
            .whitespace_nowrap();
        chip = if self.compact {
            chip.md_sized(md::type_::LABEL_SMALL, 12.0)
        } else {
            chip.md_sized(md::type_::LABEL_SMALL, 13.0)
        };
        match (fill, crate::md::glass::chip_fill()) {
            (Some(fill), _) => chip = chip.bg(fill),
            // Glass: a frosted chip with the panes' edge light.
            (None, Some(frost)) => {
                let radius = if self.compact { 14.0 } else { 16.0 };
                chip = chip.bg(frost).child(crate::md::glass::edge(radius, crate::md::glass::Light::Panel));
            }
            (None, None) => chip = chip.border_1().border_color(md::c(scheme.outline_variant)),
        }
        let content = if self.selected { scheme.on_primary } else { scheme.on_surface };
        if v.pressed {
            chip = chip.child(
                div().absolute().top_0().left_0().size_full().rounded_full().bg(md::pressed_layer(content)),
            );
        } else if v.hover_t > 0.0 {
            chip = chip.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded_full()
                    .bg(md::hover_layer(content, v.hover_t * 2.0)),
            );
        }
        let chip = chip.child(div().relative().child(self.label));
        with_click(chip, if self.disabled { None } else { self.on_click })
    }
}
