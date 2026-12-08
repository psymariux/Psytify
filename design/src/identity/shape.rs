//! Shape and line tokens (design constitution, section 3; decision D-013). Corners are a short scale, not
//! a pill: a circle stays only where the object is round (avatars, artist photos, the transport play disc,
//! the toggle track, the slider thumb, swatches, status dots). Everything else is a rectangle with at most
//! `M` of radius, and dividers are one hairline.
//!
//! Lengths are in dp. The focus ring is drawn by the frontends from [`FOCUS_W`] and [`FOCUS_GAP`].

/// No rounding: rows, panels, full-bleed regions.
pub const NONE: f32 = 0.0;
/// Artwork at every size (a print-like edge).
pub const XS: f32 = 2.0;
/// Controls: buttons, icon buttons, filter tags, fields, navigation items.
pub const S: f32 = 4.0;
/// Floating layers: menus, dialogs, tooltips.
pub const M: f32 = 8.0;
/// A circle: larger than any half height.
pub const ROUND: f32 = 1000.0;

/// The one divider weight, in device pixels (never thinner, never two weights).
pub const HAIRLINE: f32 = 1.0;
/// Focus ring thickness, dp.
pub const FOCUS_W: f32 = 2.0;
/// Gap between a control and its outset focus ring, dp.
pub const FOCUS_GAP: f32 = 2.0;

pub const SCALE: [f32; 4] = [NONE, XS, S, M];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_grows_and_a_circle_is_larger_than_any_control() {
        for pair in SCALE.windows(2) {
            assert!(pair[0] < pair[1]);
        }
        const { assert!(XS < S && S < M && M < ROUND && ROUND >= 500.0) };
    }

    #[test]
    fn lines_are_visible_and_the_ring_is_thicker_than_the_hairline() {
        const { assert!(HAIRLINE >= 1.0 && FOCUS_W >= 2.0 && FOCUS_GAP >= 1.0 && FOCUS_W > HAIRLINE) };
    }
}
