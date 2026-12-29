//! What the components are drawn with: icons, brand art, lacquer, shapes, spinners and the filter chip. Colours, type and
//! measures come only from `theme::md`.

pub mod anim;
pub mod brand;
pub mod chip;
pub mod icons;
pub mod lacquer;
pub mod progress;
pub mod shape;
pub mod tap;

/// The cell of a list row with a cover (song, artist, library entry): `identity::space::ROW`, 52 dp.
pub const ROW_H: f32 = psytify_design::identity::space::ROW;
/// The cell of an airy (Moonlit, D-017) uniform list: a `ROW_H` row with 8 dp of air above it, so rows
/// without hairlines stay apart and a section title gets room over it.
pub const ROW_AIRY_H: f32 = ROW_H + psytify_design::identity::space::S2;
