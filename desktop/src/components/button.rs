//! Button (primary, secondary, ghost, destructive).
//!
//! A primary button is a key (D-057): a lacquer face in the action colour over its lip. Pressed, the face goes down
//! at once and the lip disappears; nothing else moves. On the table ([`Button::table`]) keys throw a shadow and the
//! secondary is a key too, in white lacquer; on a slab it is a flat tint.

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity::world::Planes;
use psytify_design::identity::{self, lacquer};
use psytify_design::m3::Scheme;
use psytify_design::sprite;
use psytify_design::tokens::color::Rgba;

use super::control::{OnClick, Preview, Visual, wire, with_click};
use crate::md::lacquer::{Lacquer as _, sink};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{DisplayText as _, IdText, dp, geist_weight};
use crate::world::Look;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    /// Dialogs only: an action that deletes, in the error colour.
    Destructive,
}

/// Pulsante con etichetta.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: ButtonKind,
    icon: Option<&'static str>,
    large: bool,
    /// The one key of a page's head: taller, its label in the display face.
    hero: bool,
    /// It lies on the table, not on a slab.
    table: bool,
    /// The world it is painted in, when it is not the window's.
    look: Option<&'static Look>,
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
            hero: false,
            table: false,
            look: None,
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

    /// The one key of a page's head: 58 dp, its label in the display face. It lies on the table.
    pub fn hero(mut self) -> Self {
        (self.hero, self.table) = (true, true);
        self
    }

    /// It lies on the table: it throws a shadow, and a secondary button is a key in white lacquer.
    pub fn table(mut self) -> Self {
        self.table = true;
        self
    }

    /// Painted in another world (a key on a record's card).
    pub fn look(mut self, look: &'static Look) -> Self {
        self.look = Some(look);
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

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The height of a page's one key.
const HERO_H: f32 = 58.0;

/// The face of a button, its label's colour and, when it is a key, the lip under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Face {
    fill: Option<Rgba>,
    text: Rgba,
    lip: Option<Rgba>,
}

/// What a button of `kind` looks like with the pointer `t` of the way in (0 to 1). Pure.
fn face(kind: ButtonKind, selected: bool, table: bool, t: f32, scheme: &Scheme, planes: &Planes) -> Face {
    let ink = scheme.on_surface;
    match kind {
        ButtonKind::Primary => {
            Face { fill: Some(planes.mark), text: planes.on_mark, lip: Some(planes.mark_lip) }
        }
        ButtonKind::Secondary if selected => Face { fill: Some(planes.chosen), text: ink, lip: None },
        ButtonKind::Secondary if table => Face { fill: Some(planes.slab), text: ink, lip: Some(planes.lip) },
        ButtonKind::Secondary => {
            let tint = md::lerp(scheme.surface_container_high, scheme.surface_container_highest, t);
            Face { fill: Some(tint), text: ink, lip: None }
        }
        ButtonKind::Destructive => {
            let tint = scheme.error.with_alpha((255.0 * (0.08 + 0.05 * t)).round() as u8);
            Face { fill: Some(tint), text: scheme.error, lip: None }
        }
        ButtonKind::Ghost => {
            let rest = scheme.surface_container_high;
            let tint = rest.with_alpha((f32::from(rest.a()) * t).round() as u8);
            let text = md::lerp(scheme.on_surface_variant, ink, t);
            Face { fill: (t > 0.0).then_some(tint), text, lip: None }
        }
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Look { scheme, planes } = self.look.unwrap_or_else(crate::world::look);
        let inert = self.disabled || self.loading;
        let wired = wire(&self.id, inert, self.preview, window, cx);
        let v = if self.loading { Visual::default() } else { wired.visual };
        let t = v.hover_t;
        let selected = self.selected && self.kind == ButtonKind::Secondary;
        let Face { fill, text, lip } = face(self.kind, selected, self.table, t, scheme, planes);
        // A key that does nothing is not a key: it lies flat, its label dimmed.
        let lip = lip.filter(|_| !self.disabled);
        let fill = if self.disabled { fill.map(|_| scheme.surface_container_high) } else { fill }.map(md::c);
        let label_color = match (self.disabled, self.kind) {
            (true, ButtonKind::Primary) => md::alpha(scheme.on_surface, 0.55),
            (true, _) => md::alpha(text, 0.45),
            (false, _) => md::c(text),
        };
        let height = if self.hero {
            HERO_H
        } else if self.large {
            identity::space::CONTROL_LARGE
        } else {
            identity::space::CONTROL
        };
        let corner = if self.hero { lacquer::CARD } else { lacquer::KEY.min(height * 0.36) };
        let down = crate::motion::key_down(
            ElementId::from((self.id.clone(), "press")),
            v.pressed && !inert && lip.is_some(),
            window,
            cx,
        );
        let leading_icon = if selected && self.icon.is_none() { Some(sprite::ICON_CHECK) } else { self.icon };
        let glyph_side = if self.hero { 24.0 } else { identity::space::ICON_SMALL };
        let pad = match (self.hero, leading_icon.is_some() || self.mark.is_some()) {
            (true, _) => 26.0,
            (false, true) => 16.0,
            (false, false) => 18.0,
        };
        let mut row = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(if self.hero { 12.0 } else { 8.0 }))
            .px(dp(pad))
            .rounded(dp(corner));
        row = match lip {
            Some(edge) => {
                let row = row.h(dp(height - lacquer::LIP)).top(dp(sink(down)));
                let shadow = if self.table { md::c(planes.shadow) } else { gpui::transparent_black() };
                row.key_edge(md::c(edge), shadow, down)
            }
            None => row.h_full(),
        };
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        // The pointer lightens a key's face; a flat button has its own tint above.
        if lip.is_some() && t > 0.0 && !inert {
            row = row.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(dp(corner))
                    .bg(md::alpha(text, 0.09 * t)),
            );
        }
        if let Some(width) = self.min_width {
            row = row.min_w(dp(width));
        }
        if let Some(mark) = self.mark {
            row = row.child(gpui::svg().data(mark).flex_none().size(dp(MARK_SIDE)).text_color(label_color));
        }
        if let Some(icon) = leading_icon {
            let glyph = crate::md::icons::for_sprite(icon).unwrap_or(crate::md::icons::CHECK);
            row = row.child(crate::md::icons::Icon::new(glyph, label_color).size(glyph_side));
        }
        let label = div().text_color(label_color).whitespace_nowrap().child(self.label.clone());
        let label = if self.hero {
            label.display(lacquer::CARD_TITLE.at(21.0))
        } else {
            label.id_type(identity::typography::TRACK_TITLE).font_weight(geist_weight(600))
        };
        row = row.child(if self.loading { label.invisible() } else { label });
        if self.loading {
            row = row.child(
                div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(
                    crate::md::progress::Spinner::new().side(identity::space::ICON_SMALL).color(label_color),
                ),
            );
        }
        let ring = if self.preview == Preview::Focused {
            static_ring(corner)
        } else {
            focus_ring(corner, wired.focus.clone())
        };
        let on_click = if inert { None } else { self.on_click };
        let mut outer = wired.element.relative().flex_none().h(dp(height)).rounded(dp(corner));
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

    use psytify_design::contrast::{AA_TEXT, contrast_ratio};
    use psytify_design::identity::world::WORLDS;

    const KINDS: [ButtonKind; 4] =
        [ButtonKind::Primary, ButtonKind::Secondary, ButtonKind::Ghost, ButtonKind::Destructive];

    /// `over` as it is seen on `ground`.
    fn seen(over: Rgba, ground: Rgba) -> Rgba {
        md::lerp(ground, over.with_alpha(255), f32::from(over.a()) / 255.0).with_alpha(255)
    }

    #[test]
    fn every_label_reads_on_its_face_in_every_world() {
        for world in 0..WORLDS.len() {
            for Look { scheme, planes } in crate::world::looks_of(world) {
                for (kind, t) in KINDS.into_iter().flat_map(|kind| [(kind, 0.0), (kind, 1.0)]) {
                    // A flat button lies on a slab, a key brings its own.
                    let Face { fill, text, .. } = face(kind, false, false, t, scheme, planes);
                    let ground = fill.map_or(planes.slab, |fill| seen(fill, planes.slab));
                    let ratio = contrast_ratio(text, ground);
                    assert!(
                        ratio >= AA_TEXT,
                        "{kind:?} at {t} in {}: {ratio:.2}",
                        crate::world::of(world).key
                    );
                }
            }
        }
    }

    #[test]
    fn only_keys_have_a_lip() {
        let Look { scheme, planes } = crate::world::look();
        let lip = |kind, selected, table| face(kind, selected, table, 0.0, scheme, planes).lip.is_some();
        assert!(lip(ButtonKind::Primary, false, false) && lip(ButtonKind::Secondary, false, true));
        assert!(!lip(ButtonKind::Secondary, false, false) && !lip(ButtonKind::Secondary, true, true));
        assert!(!lip(ButtonKind::Ghost, false, true) && !lip(ButtonKind::Destructive, false, false));
    }
}
