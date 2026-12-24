//! Button (primary, secondary, ghost, destructive) and the "pressable" base with a hard ledge that
//! IconButton and the transport play also use.
//!
//! RetroUI: the button has a hard 1 AP ledge below and to the right; pressed it drops 1 AP and the
//! ledge disappears (instant, like a key). The hover raises the fill or lightens the border, eased in
//! `MOTION_HOVER` ([`Paint::eased`]), and never moves anything.

use gpui::{
    App, Div, ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Stateful,
    Styled, Window, div, px,
};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::color::{
    CONTROL_BORDER, CONTROL_BORDER_HOVER, ERROR, LEDGE_PRIMARY, LEDGE_SECONDARY, LINE_STRONG, PURE_WHITE,
    Rgba, STONE, SURFACE_RAISED, SURFACE_SELECTED, TEXT_DISABLED, TEXT_ON_LIGHT, TEXT_PRIMARY,
    TEXT_SECONDARY, WARM_WHITE,
};

use super::control::{OnClick, Preview, Visual, Wired, wire, with_click};
use crate::md::shape::{focus_ring, hairline_border, ledge, notch_box, radius, static_ring};
use crate::theme::md;
use crate::theme::{Ap, IdText, col, dp, fade, hairline, mix, r};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    /// Dialogs only: primary with an `ERROR` fill.
    Destructive,
}

/// Aspetto di un controllo con ledge in un dato stato.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub fill: Option<Rgba>,
    pub border: Option<Rgba>,
    /// Colore di etichetta e icona.
    pub text: Option<Rgba>,
    pub ledge: Option<Rgba>,
    /// Pressed: the body drops 1 AP.
    pub shifted: bool,
}

/// The button's look by kind and state (table in section 1 of the guidelines).
pub fn button_look(kind: ButtonKind, v: Visual, disabled: bool, selected: bool, inert: bool) -> Look {
    let pressed = v.pressed && !inert;
    let hovered = v.hovered && !inert;
    match kind {
        ButtonKind::Primary | ButtonKind::Destructive => {
            let (rest_fill, ledge) =
                if kind == ButtonKind::Primary { (WARM_WHITE, LEDGE_PRIMARY) } else { (ERROR, STONE) };
            if disabled {
                return Look { fill: Some(SURFACE_SELECTED), text: Some(TEXT_DISABLED), ..Look::default() };
            }
            let fill = if hovered && kind == ButtonKind::Primary { PURE_WHITE } else { rest_fill };
            Look {
                fill: Some(if inert { SURFACE_SELECTED } else { fill }),
                text: Some(if inert { TEXT_PRIMARY } else { TEXT_ON_LIGHT }),
                ledge: if pressed || inert { None } else { Some(ledge) },
                shifted: pressed || inert,
                border: None,
            }
        }
        ButtonKind::Secondary => {
            if disabled {
                return Look { border: Some(LINE_STRONG), text: Some(TEXT_DISABLED), ..Look::default() };
            }
            let border = if hovered || selected { CONTROL_BORDER_HOVER } else { CONTROL_BORDER };
            let fill = if pressed {
                Some(SURFACE_SELECTED)
            } else if hovered {
                Some(SURFACE_RAISED)
            } else {
                None
            };
            Look {
                fill,
                border: Some(border),
                text: Some(TEXT_PRIMARY),
                ledge: if pressed || inert { None } else { Some(LEDGE_SECONDARY) },
                shifted: pressed || inert,
            }
        }
        ButtonKind::Ghost => {
            if disabled {
                return Look { text: Some(TEXT_DISABLED), ..Look::default() };
            }
            let fill = if pressed {
                Some(SURFACE_SELECTED)
            } else if hovered {
                Some(SURFACE_RAISED)
            } else {
                None
            };
            Look {
                fill,
                text: Some(if hovered || pressed { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                ..Look::default()
            }
        }
    }
}

/// A look ready to draw, with the hover eased: what `pressable` paints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub fill: Option<Hsla>,
    pub border: Option<Hsla>,
    pub text: Hsla,
    /// The text token of the nearer state: sprites take a token, and a tint per frame would fill the
    /// sprite cache, so an icon swaps tint at half way (one stepped frame) while the label eases.
    pub tint: Rgba,
    pub ledge: Option<Hsla>,
    pub shifted: bool,
}

/// Between two optional tokens at `t`: a colour missing on one side is the other one, transparent.
pub fn mix_opt(a: Option<Rgba>, b: Option<Rgba>, t: f32) -> Option<Hsla> {
    match (a, b) {
        (None, None) => None,
        (Some(a), None) => Some(fade(a, 1.0 - t)),
        (None, Some(b)) => Some(fade(b, t)),
        (Some(a), Some(b)) => Some(mix(a, b, t)),
    }
}

impl Paint {
    /// A look as it is (no easing).
    pub fn of(look: Look) -> Self {
        Self::between(look, look, 0.0)
    }

    /// Between the rest and the hovered look at `t` (0 rest, 1 hovered). The ledge and the drop are never
    /// eased: a press is a key, instant.
    pub fn between(rest: Look, hover: Look, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let text =
            mix_opt(Some(rest.text.unwrap_or(TEXT_PRIMARY)), Some(hover.text.unwrap_or(TEXT_PRIMARY)), t)
                .unwrap_or_else(|| col(TEXT_PRIMARY));
        let near = if t < 0.5 { rest } else { hover };
        let ledge = near.ledge;
        Self {
            tint: near.text.unwrap_or(TEXT_PRIMARY),
            fill: mix_opt(rest.fill, hover.fill, t),
            border: mix_opt(rest.border, hover.border, t),
            text,
            ledge: ledge.map(col),
            shifted: near.shifted,
        }
    }

    /// The look of a control in `v`, with the hover eased in `MOTION_HOVER` (`Visual::hover_t`): `look` is
    /// asked for the rest and the hovered state and the two are mixed; a press snaps.
    pub fn eased(v: Visual, look: impl Fn(Visual) -> Look) -> Self {
        if v.pressed || v.force_ring {
            return Self::of(look(v));
        }
        let rest = look(Visual { hovered: false, pressed: false, ..v });
        if v.hover_t <= 0.0 {
            return Self::of(rest);
        }
        let hover = look(Visual { hovered: true, pressed: false, ..v });
        Self::between(rest, hover, v.hover_t)
    }
}

/// Builds the "pressable" element: ledge behind, notched body that drops when pressed, content,
/// focus ring. `size` is the control's size (optional width: without it, it follows the content).
pub fn pressable(
    wired: Wired,
    size: (Option<Pixels>, Pixels),
    notch: u32,
    look: Paint,
    ap: Ap,
    content: impl IntoElement,
) -> Stateful<Div> {
    let Wired { element, visual, focus } = wired;
    let ring = if visual.force_ring { static_ring(radius(notch)) } else { focus_ring(radius(notch), focus) };
    let (width, height) = size;
    let mut body = div()
        .relative()
        .h(height)
        .flex()
        .items_center()
        .justify_center()
        .text_color(look.text)
        .child(notch_box(notch, look.fill, look.border));
    if look.shifted {
        body = body.top(ap.one()).left(ap.one());
    }
    let body = match width {
        Some(w) => body.w(w),
        None => body,
    };
    let mut outer = element.relative().h(height).flex_none();
    if let Some(w) = width {
        outer = outer.w(w);
    }
    if let Some(ledge_color) = look.ledge {
        outer = outer.child(ledge(notch, ledge_color));
    }
    outer.child(body.child(content)).child(ring)
}

/// Pulsante con etichetta.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: ButtonKind,
    icon: Option<&'static str>,
    large: bool,
    selected: bool,
    loading: bool,
    disabled: bool,
    preview: Preview,
    min_width: Option<f32>,
    /// Larghezza fissa (i pulsanti a tutta colonna del modulo di accesso), contenuto al centro.
    width: Option<f32>,
    /// The vector mark of an access provider, at 20 dp: the only exception to the pixel rule
    /// (the art direction, «Sign-in logos»). Monochrome, tinted like the label.
    mark: Option<&'static [u8]>,
    on_click: Option<OnClick>,
}

/// Il lato del marchio di un provider (direzione artistica: 20 dp).
const MARK_SIDE: f32 = 20.0;

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: ButtonKind::Secondary,
            icon: None,
            large: false,
            selected: false,
            loading: false,
            disabled: false,
            preview: Preview::Live,
            min_width: None,
            width: None,
            mark: None,
            on_click: None,
        }
    }

    /// Larghezza fissa in dp, contenuto al centro.
    pub fn width(mut self, dp: f32) -> Self {
        self.width = Some(dp);
        self
    }

    /// The monochrome SVG mark of a provider before the label (see `psytify_design::brand`).
    pub fn mark(mut self, svg: &'static [u8]) -> Self {
        self.mark = Some(svg);
        self
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn primary(self) -> Self {
        self.kind(ButtonKind::Primary)
    }

    pub fn secondary(self) -> Self {
        self.kind(ButtonKind::Secondary)
    }

    pub fn ghost(self) -> Self {
        self.kind(ButtonKind::Ghost)
    }

    pub fn destructive(self) -> Self {
        self.kind(ButtonKind::Destructive)
    }

    /// Icona a sinistra (12 AP, colore dell'etichetta).
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// Height `CONTROL_H_LARGE` (the page's Play).
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Two-state button («Segui già»): only for the secondary, with the tick on the left.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The label gives way to the `loader` at the same width; the button is inert.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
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

    pub fn min_width(mut self, dp: f32) -> Self {
        self.min_width = Some(dp);
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    /// The identity button (D-013): 36 dp (44 large), `S` corners, label in the track-title role.
    /// Primary: the accent fill, `on-primary` label (D-053). Secondary: a hairline `border`, `text-primary`
    /// label; selected: `surface-elevated` fill and a check. Ghost: `text-secondary` label that rises to
    /// `text-primary` on a `surface` fill. Destructive (dialogs only): hairline and label in `error`.
    /// Hover adds an 8 % layer of the label colour, pressed 12 %; nothing moves. Keyboard focus is an outset
    /// 2 dp accent ring.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let inert = self.disabled || self.loading;
        let wired = wire(&self.id, inert, self.preview, window, cx);
        let v = if self.loading { Visual::default() } else { wired.visual };
        let t = v.hover_t;
        let selected = self.selected && self.kind == ButtonKind::Secondary;
        let (mut fill, mut text, mut border) = match self.kind {
            ButtonKind::Primary => (Some(md::c(scheme.primary)), scheme.on_primary, None),
            ButtonKind::Destructive => (None, scheme.error, Some(md::c(scheme.error))),
            ButtonKind::Secondary if selected => {
                (Some(md::c(scheme.surface_container_highest)), scheme.on_surface, None)
            }
            ButtonKind::Secondary => (None, scheme.on_surface, Some(md::c(scheme.outline_variant))),
            ButtonKind::Ghost => (None, scheme.on_surface_variant, None),
        };
        let mut label_color = md::c(text);
        if self.disabled {
            match self.kind {
                ButtonKind::Primary | ButtonKind::Destructive => {
                    fill = Some(md::c(scheme.surface_container_highest));
                    border = None;
                }
                _ => border = border.map(|_| md::alpha(scheme.outline_variant, 0.38)),
            }
            // Primary's own label is near-black: on the dimmed fill it would vanish, so it takes the light one.
            label_color = match self.kind {
                ButtonKind::Primary => md::alpha(scheme.on_surface, 0.5),
                _ => md::alpha(text, 0.38),
            };
        } else {
            match self.kind {
                ButtonKind::Secondary if !selected => {
                    border = Some(md::c(md::lerp(scheme.outline_variant, scheme.on_surface_variant, t)));
                }
                ButtonKind::Ghost => {
                    text = md::lerp(scheme.on_surface_variant, scheme.on_surface, t);
                    label_color = md::c(text);
                    if t > 0.0 {
                        fill = Some(md::alpha(scheme.surface_container_high, t));
                    }
                }
                _ => {}
            }
        }
        let height = dp(if self.large { identity::space::CONTROL_LARGE } else { identity::space::CONTROL });
        let leading_icon = if selected && self.icon.is_none() { Some(sprite::ICON_CHECK) } else { self.icon };
        // A pill wants more air at its round ends than a square button.
        let pad = if leading_icon.is_some() || self.mark.is_some() { 16.0 } else { 20.0 };
        // A pill (D-017): the ends are half circles.
        let radius = r(identity::shape::PILL);
        let mut row = div()
            .relative()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(8.0))
            .px(dp(pad))
            .rounded(radius);
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        if let Some(border) = border {
            row = hairline_border(row, hairline(window)).border_color(border);
        }
        // The state layer over the fill: 8 % hover (eased), 12 % pressed, in the label's colour.
        let layer = if inert {
            None
        } else if v.pressed {
            Some(md::alpha(text, 0.12))
        } else if t > 0.0 && self.kind != ButtonKind::Ghost {
            Some(md::alpha(text, 0.08 * t))
        } else {
            None
        };
        if let Some(layer) = layer {
            row = row.child(div().absolute().top_0().left_0().size_full().rounded(radius).bg(layer));
        }
        if let Some(width) = self.min_width {
            row = row.min_w(dp(width));
        }
        if let Some(mark) = self.mark {
            row = row.child(gpui::svg().data(mark).flex_none().size(dp(MARK_SIDE)).text_color(label_color));
        }
        if let Some(icon) = leading_icon {
            let glyph = crate::md::icons::for_sprite(icon).unwrap_or(crate::md::icons::CHECK);
            row =
                row.child(crate::md::icons::Icon::new(glyph, label_color).size(identity::space::ICON_SMALL));
        }
        let label = div()
            .id_type(identity::typography::TRACK_TITLE)
            .text_color(label_color)
            .whitespace_nowrap()
            .child(self.label.clone());
        row = row.child(if self.loading { label.invisible() } else { label });
        if self.loading {
            row = row.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        crate::md::progress::Spinner::new()
                            .side(identity::space::ICON_SMALL)
                            .color(label_color),
                    ),
            );
        }
        let ring = if self.preview == Preview::Focused {
            static_ring(identity::shape::PILL)
        } else {
            focus_ring(identity::shape::PILL, wired.focus.clone())
        };
        let on_click = if inert { None } else { self.on_click };
        let mut outer = wired.element.relative().flex_none().h(height).rounded(radius);
        if let Some(width) = self.width {
            outer = outer.w(dp(width));
            row = row.w_full();
        }
        with_click(outer.child(row).child(ring), on_click)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visual(hover_t: f32) -> Visual {
        Visual { hovered: hover_t > 0.0, hover_t, ..Visual::default() }
    }

    #[test]
    fn the_hover_eases_from_the_rest_look_to_the_hovered_one() {
        let look = |v: Visual| button_look(ButtonKind::Secondary, v, false, false, false);
        let rest = Paint::of(look(Visual::default()));
        let hover = Paint::of(look(visual(1.0)));
        assert_eq!(Paint::eased(visual(0.0), look), rest);
        assert_eq!(Paint::eased(visual(1.0), look), hover);
        // Half way: a fill that was missing at rest is the hovered fill at half opacity.
        let half = Paint::eased(visual(0.5), look);
        let fill = half.fill.unwrap_or_default();
        assert!((fill.a - 0.5).abs() < 1e-3, "fill alpha {}", fill.a);
        // The ledge never eases: a press is a key.
        assert_eq!(half.ledge, hover.ledge);
    }

    #[test]
    fn a_press_snaps_and_the_icon_tint_swaps_at_half_way() {
        let look = |v: Visual| button_look(ButtonKind::Ghost, v, false, false, false);
        let pressed = Visual { hovered: true, pressed: true, hover_t: 0.2, ..Visual::default() };
        assert_eq!(Paint::eased(pressed, look), Paint::of(look(pressed)));
        assert_eq!(Paint::eased(visual(0.4), look).tint, TEXT_SECONDARY);
        assert_eq!(Paint::eased(visual(0.6), look).tint, TEXT_PRIMARY);
    }

    #[test]
    fn a_missing_colour_mixes_as_the_other_one_transparent() {
        assert_eq!(mix_opt(None, None, 0.5), None);
        let a = mix_opt(Some(SURFACE_RAISED), None, 0.25).map(|c| c.a);
        assert!(a.is_some_and(|a| (a - 0.75).abs() < 1e-3));
    }
}
