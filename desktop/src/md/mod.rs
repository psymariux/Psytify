#![allow(dead_code)]
//! The Material 3 kit of the desktop, rebuilt in GPUI after the reference design's Compose components
//!: icons, buttons, chips, rows, cards, the slider and the surfaces of
//! menus and dialogs. Colours, type and measures come only from `theme::md` (`psytify_design::m3`).

pub mod anim;
pub mod brand;
pub mod chip;
pub mod glass;
pub mod icons;
pub mod paint;
pub mod progress;
pub mod shape;
pub mod tap;
pub mod tint;

/// A list row (song, artist, library entry): the reference design's 56 dp rows (`m3::space::ROW_H`).
pub const ROW_H: f32 = psytify_design::m3::space::ROW_H;
