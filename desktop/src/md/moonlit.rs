//! The drawn pieces of the Moonlit direction (D-017): the gentle line between page and stage, and the hero
//! title sizes. The line is drawn with GPUI paths as short strokes, so it can fade out at its ends. There is
//! no light or glow (D-019) and no arch or moon around the playing cover (D-021). Geometry is pure and tested;
//! painting takes the colours from the caller.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};

use crate::theme::dp;

/// The Home hero's display title on a wide page (D-017): larger than the `display` role, towards the concept.
pub const HERO_TITLE: f32 = 56.0;
/// Its line height.
pub const HERO_TITLE_LINE: f32 = 60.0;
/// The content width (dp) from which the Home hero's title takes [`HERO_TITLE`]; under it, the `display` role.
pub const HERO_TITLE_FROM: f32 = 680.0;
/// The display title of an object page's hero (album, artist, playlist): between the role and the Home's.
pub const OBJECT_TITLE: f32 = 48.0;
/// Its line height.
pub const OBJECT_TITLE_LINE: f32 = 54.0;

/// A point in the units of a drawing (scaled and placed by the caller).
pub type Pt = (f32, f32);

/// `n + 1` points of the cubic Bézier `a b c d`, `a` included. Pure.
pub fn cubic(a: Pt, b: Pt, c: Pt, d: Pt, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n.max(1) as f32;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            (
                w[0] * a.0 + w[1] * b.0 + w[2] * c.0 + w[3] * d.0,
                w[0] * a.1 + w[1] * b.1 + w[2] * c.1 + w[3] * d.1,
            )
        })
        .collect()
}

/// The longest piece of a faded stroke, in drawing units: a long straight side fades along its length.
const PIECE: f32 = 8.0;

/// The segments of the polyline `points`, each longer than `max` split into equal pieces. Pure.
pub fn pieces(points: &[Pt], max: f32) -> Vec<(Pt, Pt)> {
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        // A few hundred pieces at most: the truncation is the point.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (len / max.max(0.1)).ceil().max(1.0) as usize;
        #[allow(clippy::cast_precision_loss)]
        let lerp = |i: usize| {
            let t = i as f32 / n as f32;
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        };
        out.extend((0..n).map(|i| (lerp(i), lerp(i + 1))));
    }
    out
}

/// Strokes the polyline `points` (drawing units, mapped by `at`), `width` px thick, each short piece in `color`
/// at the opacity `fade` gives its midpoint.
pub fn stroke_faded(
    window: &mut Window,
    points: &[Pt],
    width: Pixels,
    color: Hsla,
    at: impl Fn(Pt) -> Point<Pixels>,
    fade: impl Fn(Pt) -> f32,
) {
    for (a, b) in pieces(points, PIECE) {
        let alpha = fade(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
        if alpha <= 0.01 {
            continue;
        }
        let mut path = PathBuilder::stroke(width);
        path.move_to(at(a));
        path.line_to(at(b));
        if let Ok(path) = path.build() {
            window.paint_path(path, Hsla { a: color.a * alpha, ..color });
        }
    }
}

/// The gentle line between page and stage: a vertical S in a `width` x 900 drawing, centred. Pure.
pub fn flow_line() -> Vec<Pt> {
    let mut points = cubic((12.0, 0.0), (0.0, 160.0), (26.0, 260.0), (4.0, 390.0), 24);
    points.extend(cubic((4.0, 390.0), (-16.0, 520.0), (20.0, 660.0), (6.0, 900.0), 24).into_iter().skip(1));
    points
}

/// The opacity of the flow line at `y` of its 900 high drawing: it comes out of nothing and goes back. Pure.
pub fn flow_fade(y: f32) -> f32 {
    let t = (y / 900.0).clamp(0.0, 1.0);
    (t / 0.25).min((1.0 - t) / 0.25).clamp(0.0, 1.0)
}

/// Paints the flow line in `bounds` (its drawing stretched to the height, centred across the width).
pub fn paint_flow(window: &mut Window, bounds: Bounds<Pixels>, color: Hsla) {
    let sy = f32::from(bounds.size.height) / 900.0;
    let sx = f32::from(dp(1.0));
    let ox = f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0 - 6.0 * sx;
    let oy = f32::from(bounds.origin.y);
    let at = |p: Pt| point(px(ox + p.0 * sx), px(oy + p.1 * sy));
    stroke_faded(window, &flow_line(), dp(1.0), color, at, |p| flow_fade(p.1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_fade_at_their_ends() {
        assert_eq!(flow_fade(0.0), 0.0);
        assert_eq!(flow_fade(450.0), 1.0);
        assert_eq!(flow_fade(900.0), 0.0);
    }

    #[test]
    fn long_sides_are_split_so_they_can_fade() {
        let split = pieces(&[(0.0, 0.0), (0.0, 20.0), (0.0, 22.0)], 8.0);
        assert_eq!(split.len(), 4);
        assert!((split[0].1.1 - 20.0 / 3.0).abs() < 1e-4);
        assert_eq!(split[3], ((0.0, 20.0), (0.0, 22.0)));
    }
}
