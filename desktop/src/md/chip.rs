//! The filter tag (D-013): 28 dp, `S` corners, a hairline at rest, `surface-elevated` when selected.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use psytify_design::identity;

use crate::components::control::{Preview, wire, with_click};
use crate::md::shape::{focus_ring, hairline_border, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, geist_weight, hairline, r};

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
    /// The identity filter tag (D-013): 28 dp, `S` corners. Rest: a hairline `border` and a `text-secondary`
    /// label; hover: `text-primary` label on a `surface` fill; pressed: `surface-elevated`; selected:
    /// `surface-elevated` fill, no border, `text-primary` label in medium weight. Keyboard focus is an
    /// outset 2 dp accent ring. Disabled is 38 %.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let t = v.hover_t;
        let radius = r(identity::shape::S);
        let (fill, text, border) = if self.disabled {
            (None, md::alpha(scheme.on_surface_variant, 0.38), Some(md::alpha(scheme.outline_variant, 0.38)))
        } else if self.selected {
            (Some(md::c(scheme.surface_container_highest)), md::c(scheme.on_surface), None)
        } else if v.pressed {
            (
                Some(md::c(scheme.surface_container_highest)),
                md::c(scheme.on_surface),
                Some(md::c(scheme.outline_variant)),
            )
        } else {
            (
                (t > 0.0).then(|| md::alpha(scheme.surface_container_high, t)),
                md::c(md::lerp(scheme.on_surface_variant, scheme.on_surface, t)),
                Some(md::c(scheme.outline_variant)),
            )
        };
        let mut chip = wired
            .element
            .relative()
            .flex_none()
            .h(dp(28.0))
            .px(dp(if self.compact { 8.0 } else { 10.0 }))
            .rounded(radius)
            .flex()
            .items_center()
            .justify_center()
            .text_color(text)
            .whitespace_nowrap()
            .id_type(identity::typography::SECONDARY_BODY);
        if self.selected {
            chip = chip.font_weight(geist_weight(500));
        }
        if let Some(fill) = fill {
            chip = chip.bg(fill);
        }
        if let Some(border) = border {
            chip = hairline_border(chip, hairline(window)).border_color(border);
        }
        let ring = if v.force_ring {
            static_ring(identity::shape::S)
        } else {
            focus_ring(identity::shape::S, wired.focus.clone())
        };
        let chip = chip.child(div().relative().child(self.label)).child(ring);
        with_click(chip, if self.disabled { None } else { self.on_click })
    }
}
