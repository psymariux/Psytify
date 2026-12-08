//! The Material 3 design system of the Psytify UI, ported from the reference design (owner decision of
//! 2026-11-29), recoloured and retyped by the identity (`identity::scheme`, Geist; D-011, D-012).
//! Values come from the reference code (paths in each module); frontends read them from here
//! (GPUI: `desktop/src/theme.rs`, Compose: the generated `PsytifyM3.kt`), never copy them.
//!
//! - [`accent`]: the fixed accent colours (seeds) of Settings › Aspetto › Colore.
//! - [`scheme`]: the M3 colour schemes (static, from the seed `#8ECAE6`, and from any seed).
//! - [`color`]: semantic colours outside the scheme (heart, active lyric, shimmer, overlays, shell).
//! - [`type_`]: the type scale (`Typo.kt`).
//! - [`shape`]: corner radii.
//! - [`space`]: gutters, gaps and component sizes.
//! - [`motion`]: durations and easings.
//! - [`elevation`]: tonal elevation (no shadows).
//! - [`glass`]: the desktop's «Liquid Glass» style (backdrop toning, fills, rims, radii).
//!
//! The legacy pixel tokens ([`crate::tokens`], [`crate::sprite`]) stay until the screens move here.

pub mod accent;
pub mod color;
pub mod elevation;
pub mod glass;
pub mod motion;
pub mod scheme;
pub mod shape;
pub mod space;
pub mod type_;

pub use scheme::{AMOLED, Brightness, DARK, LIGHT, SEED, Scheme, Variant, seed_from_pixels};
