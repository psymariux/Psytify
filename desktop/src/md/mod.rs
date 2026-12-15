#![allow(dead_code)]
//! The Material 3 kit of the desktop, rebuilt in GPUI after the reference design's Compose components
//!: icons, buttons, chips, rows, cards, the slider and the surfaces of
//! menus and dialogs. Colours, type and measures come only from `theme::md` (`psytify_design::m3`).

pub mod anim;
pub mod brand;
pub mod chip;
pub mod icons;
pub mod moonlit;
pub mod paint;
pub mod progress;
pub mod shape;
pub mod swatches;
pub mod tap;
pub mod tint;

/// The cell of a list row with a cover (song, artist, library entry): `identity::space::ROW`, 52 dp.
pub const ROW_H: f32 = psytify_design::identity::space::ROW;
/// The cell of an airy (Moonlit, D-017) uniform list: a `ROW_H` row with 8 dp of air above it, so rows
/// without hairlines stay apart and a section title gets room over it.
pub const ROW_AIRY_H: f32 = ROW_H + psytify_design::identity::space::S2;
/// A row without a cover, the sidebar and the ledgers: `identity::space::ROW_COMPACT`, 44 dp.
pub const ROW_COMPACT: f32 = psytify_design::identity::space::ROW_COMPACT;
