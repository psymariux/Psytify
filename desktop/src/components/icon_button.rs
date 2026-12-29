//! IconButton (D-013, D-057): a round target with a glyph and a tooltip (name and shortcut). It comes flat, with a
//! faint fill at rest ([`IconButton::soft`]), as a round key in white lacquer on the table ([`IconButton::table`]) and
//! as the key in the action colour ([`IconButton::primary`]): a play.

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use psytify_design::identity;
use psytify_design::identity::lacquer::LIP;
use psytify_design::tokens::motion::{MOTION_LIFT, ease_out};

use super::control::{OnClick, Preview, Visual, wire, with_click};
use super::tooltip::with_tooltip;
use crate::md::lacquer::{Lacquer as _, sink};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::{dp, md, r};
use crate::world::Look;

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
    /// A round key in white lacquer, on the table.
    table: bool,
    /// The world it is painted in, when it is not the window's.
    look: Option<&'static Look>,
    size: f32,
    /// A faint `text-primary` fill at rest (D-017).
    soft: bool,
    /// The glyph in `text-primary` at rest, not only when lit (the heart, D-020).
    bright: bool,
    /// The glyph's side, `identity::space::ICON` unless set.
    glyph: Option<f32>,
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
            table: false,
            look: None,
            size: ICON_BUTTON,
            soft: false,
            bright: false,
            glyph: None,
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

    /// The key in the action colour: a play.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    /// A round key in white lacquer that lies on the table.
    pub fn table(mut self) -> Self {
        self.table = true;
        self
    }

    /// Painted in another world: the player's own controls are in the song's.
    pub fn look(mut self, look: &'static Look) -> Self {
        self.look = Some(look);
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
    /// Lit (shuffle, repeat) is a glyph in the action colour with a dot under it, so the state is not colour alone;
    /// the heart is filled. Keyboard focus is an outset 2 dp ring.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Look { scheme, planes } = self.look.unwrap_or_else(crate::world::look);
        let inert = self.disabled || self.loading;
        let wired = wire(&self.id, inert, self.preview, window, cx);
        let v = if self.loading { Visual::default() } else { wired.visual };
        let t = v.hover_t;
        let icon_name = match (self.selected, self.icon_on) {
            (true, Some(on)) => on,
            _ => self.icon,
        };
        let key = (self.primary || self.table) && !self.disabled;
        let lit_accent = self.selected && self.on_style == OnStyle::Lime && !self.primary;
        // On a card in the action colour the play key is the other way round: white lacquer.
        let reversed = self.primary && self.table && !self.disabled;
        let (fill, tint) = if reversed {
            (Some(md::c(md::lerp(planes.slab, planes.raised, t))), md::c(planes.mark))
        } else if self.primary {
            if self.disabled {
                (Some(md::c(scheme.surface_container_high)), md::alpha(scheme.on_surface, 0.45))
            } else {
                let face = md::c(planes.mark).blend(md::alpha(planes.on_mark, 0.09 * t));
                (Some(face), md::c(planes.on_mark))
            }
        } else {
            let fill = if self.table {
                Some(md::c(md::lerp(planes.slab, planes.raised, if inert { 0.0 } else { t })))
            } else if inert && !self.soft {
                None
            } else if self.soft {
                let t = if inert { 0.0 } else { t.max(if v.pressed { 1.0 } else { 0.0 }) };
                Some(md::c(md::lerp(scheme.surface_container_high, scheme.surface_container_highest, t)))
            } else if v.pressed {
                Some(md::c(scheme.surface_container_highest))
            } else if t > 0.0 {
                Some(md::alpha(scheme.surface_container_high, t))
            } else {
                None
            };
            let tint = if self.disabled {
                md::alpha(scheme.on_surface_variant, 0.45)
            } else if lit_accent || (self.selected && self.on_style == OnStyle::Active) {
                md::c(planes.mark)
            } else if self.selected || self.bright || self.table {
                md::c(scheme.on_surface)
            } else {
                let lift = if v.pressed { 1.0 } else { t };
                md::c(md::lerp(scheme.on_surface_variant, scheme.on_surface, lift))
            };
            (fill, tint)
        };
        let side = self.size;
        // A key's face leaves the lip its room; the round one stays a circle.
        let (face_w, face_h) = match (key, self.primary) {
            (true, true) => (side, side - LIP),
            (true, false) => (side - LIP, side - LIP),
            (false, _) => (side, side),
        };
        let radius = if self.primary { side * KEY_CORNER } else { identity::shape::ROUND };
        let down = crate::motion::key_down(
            ElementId::from((self.id.clone(), "press")),
            v.pressed && !inert,
            window,
            cx,
        );
        // A flat button has nowhere to go down: its glyph gives a little instead.
        let give = if key { 1.0 } else { 1.0 - PRESS_GIVE * down };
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
            .w(dp(face_w))
            .h(dp(face_h))
            .rounded(r(radius))
            .flex()
            .items_center()
            .justify_center();
        if key {
            let edge = if self.primary && !reversed { planes.mark_lip } else { planes.lip };
            let shadow =
                if self.table && !reversed { md::c(planes.shadow) } else { gpui::transparent_black() };
            content = content.top(dp(sink(down) - LIP / 2.0)).key_edge(md::c(edge), shadow, down);
        }
        if let Some(fill) = fill {
            content = content.bg(fill);
        }
        content = if self.loading {
            content.child(crate::md::progress::Spinner::new().side(identity::space::ICON).color(tint))
        } else {
            let glyph = crate::md::icons::for_sprite(icon_name).unwrap_or(crate::md::icons::MUSIC_NOTE);
            content.child(
                crate::md::icons::Icon::new(glyph, tint)
                    .size(self.glyph.unwrap_or(identity::space::ICON) * give * pop),
            )
        };
        if lit_accent && !self.disabled {
            // The state is also a shape: a dot under the glyph.
            content = content.child(
                div()
                    .absolute()
                    .bottom(dp(2.0))
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(div().size(dp(4.0)).rounded(r(identity::shape::ROUND)).bg(md::c(planes.mark))),
            );
        }
        let ring = if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) };
        let on_click = if inert { None } else { self.on_click };
        let element = wired
            .element
            .relative()
            .flex_none()
            .size(dp(side))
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

/// The corner of a square key, over its side.
const KEY_CORNER: f32 = 0.27;
/// How much the glyph of a flat button gives under the press.
const PRESS_GIVE: f32 = 0.09;

/// The size of a glyph that has just changed, `t` (0 to 1) into the change: it grows from 0.6 and, when it says yes,
/// passes its size by a sixth before it settles. Pure.
fn glyph_pop(t: f32, yes: bool) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let over = if yes { 0.17 * (t * std::f32::consts::PI).sin() } else { 0.0 };
    0.6 + 0.4 * ease_out(t) + over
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
