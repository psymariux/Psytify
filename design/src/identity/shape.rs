//! Shape and line tokens (design constitution, section 3; decisions D-013 and D-017). D-013 set a short
//! scale of nearly square corners; the Moonlit direction (D-017) makes the desktop rounder and softer:
//! artwork tiles take [`TILE`], the hero and stage covers [`HERO`], small artwork in lists [`SOFT`], buttons
//! are pills ([`PILL`]) and icon buttons circles. `NONE` to `M` stay for rows, menus, dialogs and fields.
//!
//! Lengths are in dp. The focus ring is drawn by the frontends from [`FOCUS_W`] and [`FOCUS_GAP`].

/// No rounding: rows, panels, full-bleed regions.
pub const NONE: f32 = 0.0;
/// Small artwork in dense rows (a print-like edge); larger art takes `SOFT`, `TILE` or `HERO` (D-017).
pub const XS: f32 = 2.0;
/// Fields and filter tags. Buttons are pills and icon buttons round since D-017.
pub const S: f32 = 4.0;
/// Floating layers: menus, dialogs, tooltips.
pub const M: f32 = 8.0;
/// Small artwork in lists and the sidebar (32 to 50 dp covers), and the capsule's cover (D-017).
pub const SOFT: f32 = 10.0;
/// Artwork tiles: shelves, *Riprendi*, grids (D-017).
pub const TILE: f32 = 16.0;
/// The big covers: the Home hero and the player stage (D-017).
pub const HERO: f32 = 20.0;
/// A circle: larger than any half height.
pub const ROUND: f32 = 1000.0;
/// Buttons with a label: a pill, the two ends half circles (D-017).
pub const PILL: f32 = ROUND;

/// The one divider weight, in device pixels (never thinner, never two weights).
pub const HAIRLINE: f32 = 1.0;
/// Focus ring thickness, dp.
pub const FOCUS_W: f32 = 2.0;
/// Gap between a control and its outset focus ring, dp.
pub const FOCUS_GAP: f32 = 2.0;

pub const SCALE: [f32; 7] = [NONE, XS, S, M, SOFT, TILE, HERO];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_grows_and_a_circle_is_larger_than_any_control() {
        for pair in SCALE.windows(2) {
            assert!(pair[0] < pair[1]);
        }
        const { assert!(XS < S && S < M && M < HERO && HERO < ROUND && ROUND >= 500.0 && PILL >= ROUND) };
    }

    #[test]
    fn lines_are_visible_and_the_ring_is_thicker_than_the_hairline() {
        const { assert!(HAIRLINE >= 1.0 && FOCUS_W >= 2.0 && FOCUS_GAP >= 1.0 && FOCUS_W > HAIRLINE) };
    }
}
