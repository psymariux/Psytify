//! IconButton (D-013, D-017, D-020): a 32 dp round target with an 18 dp glyph and a tooltip (name and
//! shortcut). The "primary" look is the filled disc of the Home and page heroes; `pill()` is the transport's
//! dark pill (D-020); `soft()` gives the circle a faint fill at rest (the Home hero and the stage heart).

use gpui::{App, ElementId, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use psytify_design::identity;
use psytify_design::tokens::motion::{MOTION_FAST, MOTION_LIFT, ease_out};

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
    white: bool,
    size: f32,
    /// A faint `text-primary` fill at rest (D-017).
    soft: bool,
    /// The glyph in `text-primary` at rest, not only when lit (the heart, D-020).
    bright: bool,
    /// The glyph's side, `identity::space::ICON` unless set.
    glyph: Option<f32>,
    /// The transport's dark pill (D-020): its width in dp and its fill.
    pill: Option<(f32, Hsla)>,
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
            white: false,
            size: ICON_BUTTON,
            soft: false,
            bright: false,
            glyph: None,
            pill: None,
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

    /// The filled disc in white: the player's own play (D-053).
    pub fn white(mut self) -> Self {
        (self.primary, self.white) = (true, true);
        self
    }

    /// Side in dp (32 by default, 40 for the transport play).
    pub fn size(mut self, dp: f32) -> Self {
        self.size = dp;
        self
    }

    /// The transport's play pill (D-020): `width` dp wide and [`IconButton::size`] tall, filled with `fill` (a
    /// surface one step above its ground, never `text-primary`), the glyph in `text-primary`. No shadow, no
    /// halo: it is the one filled control of the transport and reads by its colour step alone.
    pub fn pill(mut self, width: f32, fill: Hsla) -> Self {
        self.pill = Some((width, fill));
        self
    }

    /// A faint fill at rest, so the circle reads as a button on an open page (D-017).
    pub fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    /// The glyph in `text-primary` at rest (D-020: the heart, outline or filled, is never grey or pink).
    pub fn bright(mut self) -> Self {
        self.bright = true;
        self
    }

    /// The glyph's side in dp (18 by default).
    pub fn glyph_size(mut self, side: f32) -> Self {
        self.glyph = Some(side);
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
    /// The identity icon button (D-013, D-017): a 32 dp circle (36 for the player), an 18 dp glyph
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
        // Every icon button is a circle (D-017); the transport's play is a pill (D-020).
        let radius = if self.pill.is_some() { identity::shape::PILL } else { identity::shape::ROUND };
        let lit_accent =
            self.selected && self.on_style == OnStyle::Lime && !self.primary && self.pill.is_none();
        let (fill, tint) = if let Some((_, ground)) = self.pill {
            // Hover and press lift the pill a little towards `text-primary`; it never turns white.
            let fill = if inert {
                ground.opacity(0.6)
            } else if v.pressed {
                layer_over(ground, md::alpha(scheme.on_surface, 0.10))
            } else if t > 0.0 {
                layer_over(ground, md::alpha(scheme.on_surface, 0.06 * t))
            } else {
                ground
            };
            (Some(fill), if inert { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) })
        } else if self.primary {
            // The player's own play is white, every other one the accent (D-053).
            let ground = if self.white { scheme.on_surface } else { scheme.primary };
            let fill = if inert { md::c(scheme.surface_container_highest) } else { md::c(ground) };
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
            } else if self.selected || self.bright {
                md::c(scheme.on_surface)
            } else {
                let lift = if v.pressed { 1.0 } else { t };
                md::alpha(scheme.on_surface, md::SOFT + (1.0 - md::SOFT) * lift)
            };
            (fill, tint)
        };
        let side = dp(self.size);
        let width = dp(self.pill.map_or(self.size, |(width, _)| width));
        // The disc gives way under the press and comes back; the play discs also come forward a little under the
        // pointer. Only the drawing changes: the button keeps its room and its target.
        let press = crate::motion::follow(
            ElementId::from((self.id.clone(), "press")),
            if v.pressed && !inert { 1.0 } else { 0.0 },
            MOTION_FAST,
            window,
            cx,
        );
        let scale =
            (1.0 + if self.primary && !inert { PRIMARY_LIFT * t } else { 0.0 }) * (1.0 - PRESS_GIVE * press);
        // Play to pause, a heart filling: the new glyph grows into place, past its size when it says yes.
        let changed = crate::motion::since_change(
            ElementId::from((self.id.clone(), "glyph")),
            icon_name,
            MOTION_LIFT.ms,
            window,
            cx,
        );
        let pop = changed.map_or(1.0, |ms| glyph_pop(ms as f32 / MOTION_LIFT.ms as f32, self.selected));
        let mut content = div()
            .relative()
            .flex_none()
            .w(width * scale)
            .h(side * scale)
            .rounded(r(radius))
            .flex()
            .items_center()
            .justify_center();
        if let Some(fill) = fill {
            content = content.bg(fill);
        }
        content = if self.loading {
            content.child(crate::md::progress::Spinner::new().side(identity::space::ICON).color(tint))
        } else {
            let glyph = crate::md::icons::for_sprite(icon_name).unwrap_or(crate::md::icons::MUSIC_NOTE);
            content.child(
                crate::md::icons::Icon::new(glyph, tint)
                    .size(self.glyph.unwrap_or(identity::space::ICON) * scale * pop),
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
        let element = wired
            .element
            .relative()
            .flex_none()
            .w(width)
            .h(side)
            .rounded(r(radius))
            .flex()
            .items_center()
            .justify_center();
        let element = element.child(content).child(ring);
        let element = with_click(element, on_click);
        match self.tooltip {
            Some((text, shortcut)) => with_tooltip(element, text, shortcut),
            None => element,
        }
    }
}

/// How much a play disc grows under the pointer, and how much any icon button gives under the press.
const PRIMARY_LIFT: f32 = 0.05;
const PRESS_GIVE: f32 = 0.09;

/// The size of a glyph that has just changed, `t` (0 to 1) into the change: it grows from 0.6 and, when it says yes,
/// passes its size by a sixth before it settles. Pure.
fn glyph_pop(t: f32, yes: bool) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let over = if yes { 0.17 * (t * std::f32::consts::PI).sin() } else { 0.0 };
    0.6 + 0.4 * ease_out(t) + over
}

/// `layer` painted over an opaque `fill`.
fn layer_over(fill: gpui::Hsla, layer: gpui::Hsla) -> gpui::Hsla {
    fill.blend(layer)
}

#[cfg(test)]
mod tests {
    use super::glyph_pop;

    #[test]
    fn a_changed_glyph_ends_at_its_size_and_only_a_yes_passes_it() {
        assert!((glyph_pop(0.0, true) - 0.6).abs() < 1e-4);
        for yes in [false, true] {
            assert!((glyph_pop(1.0, yes) - 1.0).abs() < 1e-4);
        }
        assert!(glyph_pop(0.6, true) > 1.05 && glyph_pop(0.6, false) <= 1.0);
    }
}
