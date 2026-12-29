//! Collage: the art of a set of tracks (the liked songs, a playlist without its own image, a mix). With four
//! different covers it is a 2 x 2 of fixed cells, each pinned to one corner of a square that clips them;
//! with fewer, the first cover alone; with none, the placeholder. Only the outer corners are rounded.
//!
//! The cells are never laid out by wrapping: GPUI rounds every authored length to whole device pixels on its
//! own, so two half-side cells in a wrapping row of the full side can add up to one pixel more than the row
//! (a side of 145 px gives cells of 73) and each would then wrap to its own line, stacking the covers in a
//! column that spills out of the tile. Here each cell is half the square rounded *up* to device pixels, so two
//! of them always cover it, and the square clips the pixels they may overlap.

use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use super::tile::Cover;
use crate::theme::{dp, zoom};

/// What a collage draws, decided from the covers alone. Pure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollageCells {
    /// No cover: the placeholder.
    Empty,
    /// Fewer than four different covers: the first one, whole.
    Single(SharedString),
    /// Four different covers in reading order: top left, top right, bottom left, bottom right.
    Grid([SharedString; 4]),
}

impl CollageCells {
    /// The cells for `urls` (in track order; repeats and empty addresses allowed): the different covers in
    /// the order they first appear. Four or more make a grid of the first four; one to three, the first alone.
    pub fn of(urls: &[SharedString]) -> Self {
        let mut distinct: Vec<&SharedString> = Vec::with_capacity(4);
        for url in urls.iter().filter(|url| !url.trim().is_empty()) {
            if !distinct.contains(&url) {
                distinct.push(url);
                if distinct.len() == 4 {
                    break;
                }
            }
        }
        match distinct.as_slice() {
            [] => Self::Empty,
            [a, b, c, d] => Self::Grid([(*a).clone(), (*b).clone(), (*c).clone(), (*d).clone()]),
            [first, ..] => Self::Single((*first).clone()),
        }
    }
}

/// The addresses among `covers` that are really addresses, in order. Pure.
pub fn usable_covers(covers: &[SharedString]) -> Vec<SharedString> {
    covers.iter().filter(|url| !url.trim().is_empty()).cloned().collect()
}

/// The side in dp of one grid cell of a collage `side` dp wide, at `zoom` and the window's `scale`: half the
/// square in whole device pixels, rounded up from the square's own size rounded up, so that two cells cover
/// the square however GPUI rounds it (they may overlap by up to two device pixels, which the square clips).
/// Pure.
pub fn cell_side(side: f32, zoom: f32, scale: f32) -> f32 {
    let per_dp = zoom * scale;
    if !(per_dp.is_finite() && per_dp > 0.0) {
        return side / 2.0;
    }
    // As GPUI computes it: the length in dp times the zoom, then times the scale.
    let full = (side * zoom * scale).ceil();
    (full / 2.0).ceil() / per_dp
}

/// The art of a set of tracks: see the module.
#[derive(IntoElement)]
pub struct Collage {
    side: f32,
    radius: f32,
    urls: Vec<SharedString>,
    disabled: bool,
    zoom: f32,
}

impl Collage {
    /// A collage `side` dp wide of `urls` (the tracks' covers in order, repeats allowed).
    pub fn new(side: f32, urls: Vec<SharedString>) -> Self {
        Self { side, radius: psytify_design::identity::shape::XS, urls, disabled: false, zoom: 0.0 }
    }

    /// The radius in dp of the outer corners (`identity::shape::TILE`, `HERO`...).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Dimmed, as an unavailable cover.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Collage {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (side, radius, disabled, zoom_in) = (self.side, self.radius, self.disabled, self.zoom);
        match CollageCells::of(&self.urls) {
            CollageCells::Empty => Cover::new(side).radius(radius).unavailable(disabled).into_any_element(),
            CollageCells::Single(url) => Cover::new(side)
                .url(Some(url))
                .radius(radius)
                .unavailable(disabled)
                .zoom(zoom_in)
                .into_any_element(),
            CollageCells::Grid([top_left, top_right, bottom_left, bottom_right]) => {
                let cell = cell_side(side, zoom(), window.scale_factor());
                let cover = |url: SharedString, corners: [f32; 4]| {
                    Cover::new(cell).url(Some(url)).corners(corners).unavailable(disabled).zoom(zoom_in)
                };
                div()
                    .relative()
                    .flex_none()
                    .size(dp(side))
                    .overflow_hidden()
                    .rounded(dp(radius))
                    .child(div().absolute().top_0().left_0().child(cover(top_left, [radius, 0.0, 0.0, 0.0])))
                    .child(
                        div().absolute().top_0().right_0().child(cover(top_right, [0.0, radius, 0.0, 0.0])),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .child(cover(bottom_left, [0.0, 0.0, 0.0, radius])),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .right_0()
                            .child(cover(bottom_right, [0.0, 0.0, radius, 0.0])),
                    )
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(names: &[&str]) -> Vec<SharedString> {
        names.iter().map(|name| SharedString::from((*name).to_owned())).collect()
    }

    #[test]
    fn no_cover_is_the_placeholder() {
        assert_eq!(CollageCells::of(&[]), CollageCells::Empty);
        assert_eq!(CollageCells::of(&urls(&["", " "])), CollageCells::Empty);
    }

    #[test]
    fn one_two_or_three_different_covers_show_the_first_alone() {
        assert_eq!(CollageCells::of(&urls(&["a"])), CollageCells::Single("a".into()));
        assert_eq!(CollageCells::of(&urls(&["a", "a", "b"])), CollageCells::Single("a".into()));
        let three = urls(&["c", "a", "c", "b", "a", "b", "c"]);
        assert_eq!(CollageCells::of(&three), CollageCells::Single("c".into()), "repeats do not make a grid");
    }

    #[test]
    fn four_or_more_different_covers_make_a_grid_of_the_first_four_in_order() {
        let four = urls(&["a", "b", "c", "d"]);
        assert_eq!(CollageCells::of(&four), CollageCells::Grid(["a", "b", "c", "d"].map(SharedString::from)));
        let many = urls(&["a", "", "a", "b", "b", "c", "a", "d", "e", "f"]);
        assert_eq!(CollageCells::of(&many), CollageCells::Grid(["a", "b", "c", "d"].map(SharedString::from)));
    }

    /// GPUI's own rounding of a length to device pixels: halves go toward zero.
    fn device(dp: f32, zoom: f32, scale: f32) -> f32 {
        let exact = dp * zoom * scale;
        let rounded = exact.round();
        if (exact - exact.trunc()).abs() == 0.5 { exact.trunc() } else { rounded }
    }

    #[test]
    fn two_cells_always_cover_the_square_and_overlap_by_two_pixels_at_most() {
        for zoom in [0.8_f32, 1.0, 1.1, 1.25, 1.5] {
            for scale in [1.0_f32, 1.25, 1.5, 2.0] {
                for tenth in 900..2600 {
                    let side = tenth as f32 / 10.0;
                    let full = device(side, zoom, scale);
                    let cell = device(cell_side(side, zoom, scale), zoom, scale);
                    assert!(2.0 * cell >= full, "side {side} zoom {zoom} scale {scale}: {cell} x 2 < {full}");
                    assert!(2.0 * cell <= full + 2.0, "side {side} zoom {zoom} scale {scale}: overlap");
                }
            }
        }
    }

    #[test]
    fn the_side_that_stacked_the_owners_tiles_now_fits() {
        // 145.25 dp at scale 1: GPUI draws the square at 145 px and each half (72.6) at 73, which wrapped.
        let cell = cell_side(145.25, 1.0, 1.0);
        assert_eq!(cell, 73.0);
        assert!(cell_side(1.0, 0.0, 1.0).is_finite());
    }
}
