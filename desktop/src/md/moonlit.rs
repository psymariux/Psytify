//! The drawn pieces of the Moonlit direction (D-017): the soft light behind the stage, the thin arch with its
//! crescent above the stage cover, and the gentle line between page and stage. Lines are drawn with GPUI paths
//! as short strokes, so a line can fade out at its ends; the light is a blurred shadow with no fill, so it never
//! has an edge. Geometry is pure and tested; painting takes the colours from the caller.

use gpui::{Bounds, Div, Hsla, PathBuilder, Pixels, Point, Styled, Window, div, point, px};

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

/// The pointed arch around the stage cover, in a 360 x 520 drawing where the cover is the square
/// (40, 78)-(320, 358): up the left side, over the point at (180, 22), down the right side. Pure.
pub fn arch() -> Vec<Pt> {
    let mut points = vec![(24.0, 520.0), (24.0, 190.0)];
    points.extend(cubic((24.0, 190.0), (24.0, 110.0), (96.0, 52.0), (180.0, 22.0), 24).into_iter().skip(1));
    points
        .extend(cubic((180.0, 22.0), (264.0, 52.0), (336.0, 110.0), (336.0, 190.0), 24).into_iter().skip(1));
    points.push((336.0, 520.0));
    points
}

/// The inner echo of the arch, on the left only (fainter). Pure.
pub fn arch_echo() -> Vec<Pt> {
    let mut points = vec![(38.0, 520.0), (38.0, 196.0)];
    points.extend(cubic((38.0, 196.0), (38.0, 124.0), (104.0, 72.0), (180.0, 44.0), 20).into_iter().skip(1));
    points
}

/// The arch's apex, where the crescent sits, in the arch drawing.
pub const ARCH_APEX: Pt = (180.0, 22.0);
/// The arch drawing's size and the cover square inside it.
pub const ARCH_W: f32 = 360.0;
pub const ARCH_H: f32 = 520.0;
pub const ARCH_COVER: (f32, f32, f32) = (40.0, 78.0, 280.0);

/// The outline of a crescent: the disc of radius `outer` at the origin minus the disc of radius `inner`
/// centred at `cut`, as a closed polygon. Pure.
pub fn crescent(outer: f32, cut: Pt, inner: f32) -> Vec<Pt> {
    let d = (cut.0 * cut.0 + cut.1 * cut.1).sqrt().max(1e-3);
    let dir = cut.1.atan2(cut.0);
    // The half angles of the two arcs, from each centre, at the circles' crossings.
    let phi = ((outer * outer + d * d - inner * inner) / (2.0 * outer * d)).clamp(-1.0, 1.0).acos();
    let theta = ((inner * inner + d * d - outer * outer) / (2.0 * inner * d)).clamp(-1.0, 1.0).acos();
    let steps = 28;
    let mut points = Vec::with_capacity(2 * steps + 2);
    // The outer rim, the long way round, away from the cut.
    for i in 0..=steps {
        let a = dir + phi + (std::f32::consts::TAU - 2.0 * phi) * i as f32 / steps as f32;
        points.push((outer * a.cos(), outer * a.sin()));
    }
    // The inner rim, back through the side that faces the outer centre.
    let back = dir + std::f32::consts::PI;
    for i in 0..=steps {
        let a = back + theta - 2.0 * theta * i as f32 / steps as f32;
        points.push((cut.0 + inner * a.cos(), cut.1 + inner * a.sin()));
    }
    points
}

/// The opacity of the arch at height `y` of its drawing: whole down to 55 %, then fading to nothing. Pure.
pub fn arch_fade(y: f32) -> f32 {
    let from = ARCH_H * 0.55;
    if y <= from { 1.0 } else { (1.0 - (y - from) / (ARCH_H - from)).clamp(0.0, 1.0) }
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

/// Fills the closed polygon `points` (mapped by `at`) in `color`.
pub fn fill_polygon(window: &mut Window, points: &[Pt], color: Hsla, at: impl Fn(Pt) -> Point<Pixels>) {
    let mapped: Vec<Point<Pixels>> = points.iter().map(|p| at(*p)).collect();
    let mut path = PathBuilder::fill();
    path.add_polygon(&mapped, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Paints the arch with its echo and the crescent at the apex, the drawing scaled to `bounds`.
pub fn paint_arch(window: &mut Window, bounds: Bounds<Pixels>, line: Hsla, crescent_color: Hsla) {
    let scale = f32::from(bounds.size.width) / ARCH_W;
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let at = |p: Pt| point(px(ox + p.0 * scale), px(oy + p.1 * scale));
    let width = dp(1.0);
    stroke_faded(window, &arch(), width, line, at, |p| arch_fade(p.1));
    stroke_faded(window, &arch_echo(), width, Hsla { a: line.a * 0.45, ..line }, at, |p| arch_fade(p.1));
    let moon = crescent(7.5, (3.4, -2.6), 6.4);
    let apex = |p: Pt| at((ARCH_APEX.0 + p.0, ARCH_APEX.1 + p.1));
    fill_polygon(window, &moon, crescent_color, apex);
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

/// A pool of light: an ellipse `w` x `h` dp at (`x`, `y`) dp (its top left), blurred by `blur` dp, in `color`.
/// It is a shadow with no fill, so it has no edge and takes no pointer.
pub fn light(x: f32, y: f32, w: f32, h: f32, blur: f32, color: Hsla) -> Div {
    div().absolute().left(dp(x)).top(dp(y)).w(dp(w)).h(dp(h)).rounded(dp(w.min(h) / 2.0)).shadow(vec![
        gpui::BoxShadow {
            color,
            offset: point(px(0.0), px(0.0)),
            blur_radius: dp(blur),
            spread_radius: px(0.0),
            inset: false,
        },
    ])
}

/// The brightest channel of the stage's ember light: a cover's deep colour is lifted to it (hue kept), so the
/// warm light reads on the dark window without turning into a second accent.
pub const EMBER_PEAK: u8 = 150;

/// A cover's deep colour lifted to `EMBER_PEAK` on its brightest channel, hue and alpha kept; grey stays grey.
/// Never darkens a colour already brighter. Pure.
pub fn ember(color: psytify_design::tokens::color::Rgba) -> psytify_design::tokens::color::Rgba {
    let [r, g, b, a] = color.0;
    let peak = r.max(g).max(b);
    if peak == 0 || peak >= EMBER_PEAK {
        return color;
    }
    let scale = f32::from(EMBER_PEAK) / f32::from(peak);
    // The scaled channels stay within 0..=EMBER_PEAK.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lift = |c: u8| (f32::from(c) * scale).round().min(255.0) as u8;
    psytify_design::tokens::color::Rgba([lift(r), lift(g), lift(b), a])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arch_rises_to_its_point_and_ends_where_it_started() {
        let arch = arch();
        let top = arch.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!((top - ARCH_APEX.1).abs() < 0.5);
        assert_eq!(arch.first(), Some(&(24.0, 520.0)));
        assert_eq!(arch.last(), Some(&(336.0, 520.0)));
        assert!(arch.iter().all(|p| p.0 >= 24.0 && p.0 <= 336.0));
    }

    #[test]
    fn the_crescent_keeps_to_the_disc_and_misses_the_cut() {
        let (cut, inner) = ((3.4, -2.6), 6.4);
        for p in crescent(7.5, cut, inner) {
            assert!((p.0 * p.0 + p.1 * p.1).sqrt() <= 7.5 + 1e-3);
            let dx = (p.0 - cut.0, p.1 - cut.1);
            assert!((dx.0 * dx.0 + dx.1 * dx.1).sqrt() >= inner - 1e-3);
        }
    }

    #[test]
    fn the_crescent_outline_does_not_jump() {
        let moon = crescent(7.5, (3.4, -2.6), 6.4);
        for pair in moon.windows(2) {
            let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
            assert!((dx * dx + dy * dy).sqrt() < 2.0, "{pair:?}");
        }
    }

    #[test]
    fn lines_fade_at_their_ends() {
        assert_eq!(arch_fade(0.0), 1.0);
        assert_eq!(arch_fade(ARCH_H), 0.0);
        assert_eq!(flow_fade(0.0), 0.0);
        assert_eq!(flow_fade(450.0), 1.0);
        assert_eq!(flow_fade(900.0), 0.0);
    }

    #[test]
    fn the_ember_lifts_a_deep_colour_and_keeps_its_hue() {
        use psytify_design::tokens::color::Rgba;
        assert_eq!(ember(Rgba([80, 40, 20, 255])).0, [150, 75, 38, 255]);
        assert_eq!(ember(Rgba([200, 100, 50, 255])).0, [200, 100, 50, 255]);
        assert_eq!(ember(Rgba([0, 0, 0, 255])).0, [0, 0, 0, 255]);
    }

    #[test]
    fn long_sides_are_split_so_they_can_fade() {
        let split = pieces(&[(0.0, 0.0), (0.0, 20.0), (0.0, 22.0)], 8.0);
        assert_eq!(split.len(), 4);
        assert!((split[0].1.1 - 20.0 / 3.0).abs() < 1e-4);
        assert_eq!(split[3], ((0.0, 20.0), (0.0, 22.0)));
    }
}
