//! Spacing, grid and control sizes (design constitution, sections 3 and 7; decision D-013), in dp. One
//! 4 dp scale, a 12-column grid with 24 dp gutters, margins from `tokens::size::FRAME_MARGIN` (32) and
//! `FRAME_MARGIN_NARROW` (24).

pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 24.0;
pub const S6: f32 = 32.0;
pub const S7: f32 = 48.0;
pub const S8: f32 = 64.0;

pub const SCALE: [f32; 8] = [S1, S2, S3, S4, S5, S6, S7, S8];

pub const GRID_COLUMNS: u32 = 12;
pub const GRID_GUTTER: f32 = 24.0;

/// A track row with a cover.
pub const ROW: f32 = 52.0;
/// A row without a cover (album pages, the sidebar, ledgers).
pub const ROW_COMPACT: f32 = 44.0;
/// Buttons, fields.
pub const CONTROL: f32 = 36.0;
/// The labelled primary action of a page.
pub const CONTROL_LARGE: f32 = 44.0;
/// Icon inside a control, and its small variant.
pub const ICON: f32 = 18.0;
pub const ICON_SMALL: f32 = 16.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_grows() {
        for pair in SCALE.windows(2) {
            assert!(pair[0] < pair[1]);
        }
    }

    #[test]
    fn sizes_are_ordered_and_fit_their_rows() {
        const {
            assert!(ROW_COMPACT < ROW && CONTROL < CONTROL_LARGE && ICON_SMALL < ICON);
            assert!(CONTROL < ROW_COMPACT && ICON < CONTROL);
            assert!(GRID_GUTTER > 0.0);
        }
        assert_eq!(GRID_COLUMNS, 12);
    }
}
