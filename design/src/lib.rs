//! Psytify design: the design tokens as plain data without a graphics framework. Each frontend converts
//! them to its own types, so the Kotlin app (Android) and GPUI (desktop) share one identity.
//!
//! - [`identity`]: the canonical Psytify identity ("Contemporary Japanese Music Design"): palette, the three
//!   intensity levels, type roles and timings. Authority: `docs/design/PSYTIFY_DESIGN_CONSTITUTION.md`.
//!   Defined and tested; the frontends have not switched to it yet (see `docs/design/tokens.md`).
//! - [`m3`]: the Material 3 system (schemes from the seed and from any colour,
//!   type, shapes, spacing, motion). New UI uses only this. Source: `docs/design/PSYTIFY_DESIGN_TOKENS.md`.
//!
//! Legacy pixel art system, kept until the screens move to [`m3`]:
//!
//! - [`tokens`]: `pub const` values (palette, spaces, shapes, types, layout, motion, z levels).
//!   Source of the values: `docs/design/PSYTIFY_PIXEL_TOKENS.md` (superseded).
//! - [`scale`]: device pixels per pixel art pixel (`art_px`) and grid alignment.
//! - [`sprite`]: embedded sprite sheet (decoded once), integer upscaling and an LRU cache
//!   with a declared capacity.
//! - [`contrast`]: relative luminance and WCAG 2.x contrast ratio.
//! - [`brand`]: the monochrome SVG marks of the access providers (the only vector exception).
//!
//! No GPUI or Kotlin type enters here; the full pipeline is in
//! `docs/design/PSYTIFY_PIXEL_ART_GUIDELINES.md` (section 10).

pub mod brand;
pub mod contrast;
pub mod identity;
pub mod m3;
pub mod scale;
pub mod sprite;
pub mod tokens;
