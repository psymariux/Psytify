//! IconButton: Material 3 (the reference design), a 40 dp round target with a 24 dp Material Symbols glyph and a tooltip
//! (name and shortcut). The "primary" look is the filled disc of the play buttons.

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use super::control::{OnClick, Preview, Visual, wire, with_click};
use super::tooltip::with_tooltip;
use crate::theme::{dp, md};

/// Material's standard icon button: a 40 dp target.
const ICON_BUTTON: f32 = 40.0;

/// How a lit state is marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnStyle {
    /// `STATE_ON` icon (lime) plus a lime dot below: shuffle, repeat.
    Lime,
    /// `ICON_ACTIVE` icon, without lime: the "like" heart (it is not a playback state).
    Active,
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: &'static str,
    /// Filled icon used when the button is lit (`icon_heart_fill`).
    icon_on: Option<&'static str>,
    selected: bool,
    on_style: OnStyle,
    disabled: bool,
    loading: bool,
    primary: bool,
    size: f32,
    tooltip: Option<(SharedString, Option<SharedString>)>,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            icon_on: None,
            selected: false,
            on_style: OnStyle::Lime,
            disabled: false,
            loading: false,
            primary: false,
            size: ICON_BUTTON,
            tooltip: None,
            preview: Preview::Live,
            on_click: None,
        }
    }

    /// Acceso/spento (toggle).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_style(mut self, style: OnStyle) -> Self {
        self.on_style = style;
        self
    }

    /// Icon to show when lit.
    pub fn icon_on(mut self, icon: &'static str) -> Self {
        self.icon_on = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Waiting: `SURFACE_SELECTED` fill with the `loader` in place of the icon.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Aspetto primario (fill `WARM_WHITE`, ledge, icona scura).
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    /// Side in dp (32 by default, 40 for the transport play).
    pub fn size(mut self, dp: f32) -> Self {
        self.size = dp;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>, shortcut: Option<&str>) -> Self {
        self.tooltip = Some((text.into(), shortcut.map(|s| SharedString::from(s.to_owned()))));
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

impl RenderOnce for IconButton {
    /// Material 3 icon button (the reference design's `IconButton`): a round state layer, the Material glyph in
    /// `onSurfaceVariant` at rest and `onSurface` on hover; lit = `primary` (shuffle, repeat) or `onSurface`
    /// (the heart); the primary look is a filled `onSurface` disc with a dark glyph (play buttons).
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let inert = self.disabled || self.loading;
        let wired = wire(&self.id, inert, self.preview, window, cx);
        let v = if self.loading { Visual::default() } else { wired.visual };
        let icon_name = match (self.selected, self.icon_on) {
            (true, Some(on)) => on,
            _ => self.icon,
        };
        let (fill, tint) = if self.primary {
            let fill = if inert { md::alpha(scheme.on_surface, 0.12) } else { md::c(scheme.on_surface) };
            let fill = if v.hovered && !inert { fill.blend(md::alpha(scheme.surface, 0.08)) } else { fill };
            (Some(fill), if inert { scheme.on_surface_variant } else { scheme.surface })
        } else {
            let layer = if v.pressed {
                Some(md::pressed_layer(scheme.on_surface))
            } else if v.hover_t > 0.0 {
                Some(md::hover_layer(scheme.on_surface, v.hover_t))
            } else {
                None
            };
            let tint = if self.disabled {
                scheme.on_surface.with_alpha(97)
            } else if self.selected {
                match self.on_style {
                    OnStyle::Lime => scheme.primary,
                    OnStyle::Active => scheme.on_surface,
                }
            } else if v.hovered || v.pressed {
                scheme.on_surface
            } else {
                scheme.on_surface_variant
            };
            (layer, tint)
        };
        let side = dp(self.size);
        let mut content =
            div().relative().flex_none().size(side).rounded_full().flex().items_center().justify_center();
        if let Some(fill) = fill {
            content = content.bg(fill);
        }
        content = if self.loading {
            content.child(crate::md::progress::Spinner::new().color(md::c(tint)))
        } else {
            let glyph = crate::md::icons::for_sprite(icon_name).unwrap_or(crate::md::icons::MUSIC_NOTE);
            let icon = (self.size * 0.6).clamp(16.0, 24.0);
            content.child(crate::md::icons::Icon::new(glyph, md::c(tint)).size(icon))
        };
        let on_click = if inert { None } else { self.on_click };
        let element = wired.element.flex_none().size(side).rounded_full().child(content);
        let element = with_click(element, on_click);
        match self.tooltip {
            Some((text, shortcut)) => with_tooltip(element, text, shortcut),
            None => element,
        }
    }
}
