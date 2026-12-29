//! Lacquer in GPUI (D-057): a slab has a lip on its lower edge and throws a hard shadow on the table, a key does the
//! same and goes down when pressed. The light comes from the upper left; nothing here is blurred.

use gpui::{BoxShadow, Div, Hsla, IntoElement, ParentElement, Styled, div, px};
use psytify_design::identity::lacquer::{
    CARD, LEAN, LIP, LIP_PRESSED, SLAB, THROW_CARD, THROW_KEY, THROW_SLAB,
};
use psytify_design::identity::world::Planes;

use crate::theme::{dp, md, raw, zoom};

/// The shadow of a thing under a hard sun: its shape swept along the light in one colour. `throw` dp to the right.
pub fn sun(throw: f32, color: Hsla) -> Vec<BoxShadow> {
    let throw = throw * zoom();
    // One copy every two pixels: the sweep has no steps, and a slab costs four quads.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let copies = (throw.abs() / 2.0).ceil().max(1.0) as u16;
    (1..=copies)
        .rev()
        .map(|i| {
            let along = throw * f32::from(i) / f32::from(copies);
            BoxShadow::new(px(along), px(along.abs() * LEAN), color)
        })
        .collect()
}

/// A lip of `lip` dp in `edge` under the thing, and the shadow both throw.
pub fn standing(throw: f32, lip: f32, edge: Hsla, shadow: Hsla) -> Vec<BoxShadow> {
    // A key on a slab throws no shadow of its own.
    let mut out = if shadow.a > 0.0 { sun(throw, shadow) } else { Vec::new() };
    // The shadow is that of the thing and its lip together.
    for copy in &mut out {
        copy.offset.y += dp(lip);
    }
    out.push(BoxShadow::new(px(0.0), dp(lip), edge));
    out
}

/// How dark the shadow of a floating thing is.
const FLOATING_SHADE: f32 = 0.22;

/// Things made of lacquer.
pub trait Lacquer: Styled + Sized {
    /// A big slab: sidebar, list, side panel, player bar.
    fn lacquer(self) -> Self {
        self.lacquer_of(md::planes(), SLAB, THROW_SLAB)
    }

    /// A card.
    fn lacquer_card(self) -> Self {
        self.lacquer_of(md::planes(), CARD, THROW_CARD)
    }

    /// A slab in the planes of a world, with its corners and the length of its shadow.
    fn lacquer_of(self, planes: &Planes, radius: f32, throw: f32) -> Self {
        self.bg(raw(planes.slab)).rounded(dp(radius)).shadow(standing(
            throw,
            LIP,
            raw(planes.lip),
            raw(planes.shadow),
        ))
    }

    /// What floats over everything (menus, dialogs, notices): its shadow lies on slabs and on the table alike, so it
    /// is the ink let down, not the table's own shade.
    fn floating(self, radius: f32) -> Self {
        let planes = md::planes();
        self.bg(raw(planes.slab)).rounded(dp(radius)).shadow(standing(
            THROW_CARD,
            LIP,
            raw(planes.lip),
            md::alpha(md::scheme().scrim, FLOATING_SHADE),
        ))
    }

    /// A key at rest (`down` 0) or pressed (`down` 1): the face goes down over its lip, and the shadow with it. The
    /// caller moves the face by [`sink`].
    fn key_edge(self, edge: Hsla, shadow: Hsla, down: f32) -> Self {
        let lip = LIP + (LIP_PRESSED - LIP) * down;
        self.shadow(standing(THROW_KEY * (1.0 - 0.6 * down), lip, edge, shadow))
    }
}

impl<T: Styled + Sized> Lacquer for T {}

/// How far the face of a key has gone down, in dp.
pub fn sink(down: f32) -> f32 {
    (LIP - LIP_PRESSED) * down
}

/// Where a row is in a slab that a list draws row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub first: bool,
    pub last: bool,
}

impl Place {
    /// Row `ix` of `len`.
    pub fn of(ix: usize, len: usize) -> Self {
        Self { first: ix == 0, last: ix + 1 >= len }
    }
}

/// The air between the edge of a slab and its rows.
pub const SLAB_PAD: f32 = 8.0;

/// One row's piece of a slab: a virtual list draws only the rows on screen, and each brings its own stretch of the
/// slab, its corners at the ends and its part of the shadow. Laid one after the other they are one slab.
pub fn slice(place: Place, content: impl IntoElement) -> Div {
    let planes = md::planes();
    let mut shadow = sun(THROW_SLAB, raw(planes.shadow));
    for copy in &mut shadow {
        copy.offset.y += dp(LIP);
    }
    if place.last {
        shadow.push(BoxShadow::new(px(0.0), dp(LIP), raw(planes.lip)));
    }
    let mut piece =
        div().relative().w_full().px(dp(SLAB_PAD)).bg(raw(planes.slab)).shadow(shadow).child(content);
    if place.first {
        piece = piece.rounded_t(dp(SLAB)).pt(dp(SLAB_PAD));
    }
    if place.last {
        piece = piece.rounded_b(dp(SLAB)).pb(dp(SLAB_PAD));
    }
    piece
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_one_is_a_whole_slab() {
        assert_eq!(Place::of(0, 1), Place { first: true, last: true });
        assert_eq!(Place::of(1, 3), Place { first: false, last: false });
        assert_eq!(Place::of(2, 3), Place { first: false, last: true });
    }

    #[test]
    fn a_shadow_falls_right_and_down_and_is_drawn_from_the_farthest() {
        let shadow = sun(8.0, gpui::black());
        assert_eq!(shadow.len(), 4);
        assert_eq!(shadow[0].offset.x, px(8.0));
        assert!(shadow.windows(2).all(|pair| pair[0].offset.x > pair[1].offset.x));
        assert!(shadow.iter().all(|copy| copy.offset.y > px(0.0)));
        // A low sun on the other side: to the left, still downwards.
        assert!(
            sun(-8.0, gpui::black()).iter().all(|copy| copy.offset.x < px(0.0) && copy.offset.y > px(0.0))
        );
    }

    #[test]
    fn the_lip_is_drawn_last_and_a_pressed_key_is_lower() {
        let edge = gpui::red();
        let all = standing(8.0, LIP, edge, gpui::black());
        let lip = all.last().expect("a lip");
        assert_eq!((lip.offset.x, lip.offset.y, lip.color), (px(0.0), px(LIP), edge));
        assert!(sink(0.0).abs() < 1e-6 && sink(1.0) > 0.0 && sink(1.0) < LIP);
    }
}
