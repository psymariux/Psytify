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
pub mod tap;
pub mod tint;

/// The cell of a list row with a cover (song, artist, library entry): `identity::space::ROW`, 52 dp.
pub const ROW_H: f32 = psytify_design::identity::space::ROW;
/// A row without a cover, the sidebar and the ledgers: `identity::space::ROW_COMPACT`, 44 dp.
pub const ROW_COMPACT: f32 = psytify_design::identity::space::ROW_COMPACT;
