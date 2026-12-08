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
//!
//! Status: defined and tested here. The desktop and Android frontends still read [`crate::m3`] until the
//! screens move over (restyle phase 1); nothing in the running app uses this module yet.

pub mod intensity;
pub mod motion;
pub mod palette;
pub mod typography;

pub use intensity::{Intensity, Surface};
