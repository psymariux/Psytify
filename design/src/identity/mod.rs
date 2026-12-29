//! The canonical identity of Psytify: "Contemporary Japanese Music Design" (quiet interface, expressive
//! music, original identity). Plain data, no graphics framework, like the rest of this crate.
//!
//! Authority: `docs/design/PSYTIFY_DESIGN_CONSTITUTION.md`. Values and status of each token:
//! `docs/design/tokens.md`. A value is changed here only together with a recorded decision in
//! `docs/design/design-decisions.md`.
//!
//! - [`palette`]: the canonical semantic colours.
//! - [`intensity`]: the three permanent visual intensity levels and which surface uses which.
//! - [`typography`]: the semantic type roles (Geist Sans, Geist Mono, Noto Sans JP fallback).
//! - [`motion`]: the timing tokens.
//! - [`intro`]: the opening animation's timelines (D-025).
//! - [`shape`]: corner radii, the hairline and the focus ring (D-013).
//! - [`space`]: the spacing scale, the grid and control and row sizes (D-013).
//! - [`scheme`]: the fixed dark Psytify scheme, every Material role, the default accent's scheme.
//! - [`world`]: the desktop's worlds, their planes under each light and the scheme of every Material role (D-057).
//! - [`lacquer`]: what the desktop is made of: slabs, keys, sleeves, the sun, the display type (D-057).
//!
//! Status: the palette reaches the frontends through [`scheme::SCHEME`] (the default accent «Psytify» in
//! [`crate::m3::accent`]) and the semantic colours of [`crate::m3::color`]; the other modules are still
//! being adopted screen by screen (restyle phase 1).

pub mod intensity;
pub mod intro;
pub mod lacquer;
pub mod motion;
pub mod palette;
pub mod scheme;
pub mod shape;
pub mod space;
pub mod typography;
pub mod world;

pub use intensity::{Intensity, Surface};
