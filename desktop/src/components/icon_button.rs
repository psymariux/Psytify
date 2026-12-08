//! IconButton (D-013, D-017): a 32 dp round target with an 18 dp Lucide glyph and a tooltip (name and
//! shortcut). The "primary" look is the filled disc of the play buttons; `soft()` gives the circle a faint
//! fill at rest (the Home hero and the stage heart).

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use psytify_design::identity;

use super::control::{OnClick, Preview, Visual, wire, with_click};
use super::tooltip::with_tooltip;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::{dp, md, r};

/// The default target: 32 dp (the player passes 36).
const ICON_BUTTON: f32 = 32.0;

/// How a lit state is marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnStyle {
    /// Accent icon plus a 4 dp accent dot below: shuffle, repeat.
    Lime,
    /// `text-primary` icon, without the accent: the "like" heart (it is not a playback state).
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
    /// A faint `text-primary` fill at rest (D-017).
    soft: bool,
    /// The glyph's side, `identity::space::ICON` unless set.
    glyph: Option<f32>,
    /// A soft coloured light around the disc (the stage's play disc).
    halo: Option<gpui::Hsla>,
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
            soft: false,
            glyph: None,
            halo: None,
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

    /// A faint fill at rest, so the circle reads as a button on an open page (D-017).
    pub fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    /// The glyph's side in dp (18 by default).
    pub fn glyph_size(mut self, side: f32) -> Self {
        self.glyph = Some(side);
        self
    }

    /// A soft light of `color` around the button (a blurred shadow, no offset).
    pub fn halo(mut self, color: gpui::Hsla) -> Self {
        self.halo = Some(color);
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
    /// The identity icon button (D-013, D-017): a 32 dp circle (36 for the player), an 18 dp Lucide glyph
    /// in `text-secondary` that rises to `text-primary` on hover over a `surface` fill; pressed is
    /// `surface-elevated`. Lit (shuffle, repeat) is an accent glyph with a 4 dp dot under it, so the state
    /// is not colour alone; the heart stays `text-primary`. `primary()` is the filled transport disc, the
    /// one circle of the controls. Keyboard focus is an outset 2 dp ring (a circle around the disc).
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let inert = self.disabled || self.loading;
        let wired = wire(&self.id, inert, self.preview, window, cx);
        let v = if self.loading { Visual::default() } else { wired.visual };
        let t = v.hover_t;
        let icon_name = match (self.selected, self.icon_on) {
            (true, Some(on)) => on,
            _ => self.icon,
        };
        // Every icon button is a circle (D-017).
        let radius = identity::shape::ROUND;
        let lit_accent = self.selected && self.on_style == OnStyle::Lime && !self.primary;
        let (fill, tint) = if self.primary {
            let fill = if inert { md::c(scheme.surface_container_highest) } else { md::c(scheme.on_surface) };
            let layer = if inert {
                None
            } else if v.pressed {
                Some(md::alpha(scheme.background, 0.12))
            } else if t > 0.0 {
                Some(md::alpha(scheme.background, 0.08 * t))
            } else {
                None
            };
            let fill = layer.map_or(fill, |layer| layer_over(fill, layer));
            (Some(fill), if inert { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.background) })
        } else {
            let rest = if self.soft { 0.08 } else { 0.0 };
            let fill = if inert && !self.soft {
                None
            } else if v.pressed && !inert {
                Some(md::c(scheme.surface_container_highest))
            } else if self.soft {
                Some(md::alpha(scheme.on_surface, rest + 0.06 * if inert { 0.0 } else { t }))
            } else if t > 0.0 && !inert {
                Some(md::alpha(scheme.surface_container_high, t))
            } else {
                None
            };
            let tint = if self.disabled {
                md::alpha(scheme.on_surface_variant, 0.38)
            } else if lit_accent {
                md::c(scheme.primary)
            } else if self.selected {
                md::c(scheme.on_surface)
            } else {
                md::c(md::lerp(scheme.on_surface_variant, scheme.on_surface, if v.pressed { 1.0 } else { t }))
            };
            (fill, tint)
        };
        let side = dp(self.size);
        let mut content =
            div().relative().flex_none().size(side).rounded(r(radius)).flex().items_center().justify_center();
        if let Some(fill) = fill {
            content = content.bg(fill);
        }
        content = if self.loading {
            content.child(crate::md::progress::Spinner::new().side(identity::space::ICON).color(tint))
        } else {
            let glyph = crate::md::icons::for_sprite(icon_name).unwrap_or(crate::md::icons::MUSIC_NOTE);
            content.child(
                crate::md::icons::Icon::new(glyph, tint).size(self.glyph.unwrap_or(identity::space::ICON)),
            )
        };
        if lit_accent && !self.disabled {
            // The state is also a shape: a 4 dp dot under the glyph.
            content =
                content.child(
                    div().absolute().bottom(dp(3.0)).left_0().w_full().flex().justify_center().child(
                        div().size(dp(4.0)).rounded(r(identity::shape::ROUND)).bg(md::c(scheme.primary)),
                    ),
                );
        }
        let ring = if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) };
        let on_click = if inert { None } else { self.on_click };
        let mut element = wired.element.relative().flex_none().size(side).rounded(r(radius));
        if let (Some(halo), false) = (self.halo, inert) {
            element = element.shadow(vec![
                gpui::BoxShadow {
                    color: halo,
                    offset: gpui::point(gpui::px(0.0), dp(10.0)),
                    blur_radius: dp(36.0),
                    spread_radius: gpui::px(0.0),
                    inset: false,
                },
                gpui::BoxShadow {
                    color: md::alpha(scheme.on_surface, 0.04),
                    offset: gpui::point(gpui::px(0.0), gpui::px(0.0)),
                    blur_radius: gpui::px(0.0),
                    spread_radius: dp(8.0),
                    inset: false,
                },
            ]);
        }
        let element = element.child(content).child(ring);
        let element = with_click(element, on_click);
        match self.tooltip {
            Some((text, shortcut)) => with_tooltip(element, text, shortcut),
            None => element,
        }
    }
}

/// `layer` painted over an opaque `fill`.
fn layer_over(fill: gpui::Hsla, layer: gpui::Hsla) -> gpui::Hsla {
    fill.blend(layer)
}
