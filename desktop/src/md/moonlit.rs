//! The drawn pieces of the Moonlit direction (D-017): the gentle line between page and stage, and the hero
//! title sizes. The line is drawn with GPUI paths as short strokes, so it can fade out at its ends. There is
//! no light or glow (D-019) and no arch or moon around the playing cover (D-021). Geometry is pure and tested;
//! painting takes the colours from the caller.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};

use psytify_design::identity::typography::{DISPLAY, PAGE_TITLE};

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

/// The sizes a hero title steps down through when it is long, as (size, line height) in dp, largest first:
/// the Home's large display, the object pages' display, the `display` role's range, the page title. A long
/// title takes a smaller step instead of being cut or running over the cover (D-017).
pub const TITLE_STEPS: [(f32, f32); 5] = [
    (HERO_TITLE, HERO_TITLE_LINE),
    (OBJECT_TITLE, OBJECT_TITLE_LINE),
    (DISPLAY.max_size, DISPLAY.line + 4.0),
    (DISPLAY.min_size, DISPLAY.min_size + 6.0),
    (PAGE_TITLE.max_size, PAGE_TITLE.line),
];
/// The steps of an object page's hero (album, artist, playlist): from [`OBJECT_TITLE`] down.
pub const OBJECT_STEPS: &[(f32, f32)] = &[TITLE_STEPS[1], TITLE_STEPS[2], TITLE_STEPS[3], TITLE_STEPS[4]];
/// The most lines a hero title takes; past that it ends with an ellipsis.
pub const TITLE_MAX_LINES: usize = 3;

/// A generous estimate of a glyph's advance in em for the semibold display face: a space, a narrow mark, a
/// lower-case letter, a capital or digit, and a wide (CJK) character. Generous so that the estimate errs
/// towards a smaller step, never towards a line that does not fit.
fn advance(c: char) -> f32 {
    match c {
        ' ' => 0.3,
        '(' | ')' | '[' | ']' | '\'' | '’' | '.' | ',' | ':' | ';' | '!' | '|' | 'i' | 'l' | 'j' | 'I' => {
            0.32
        }
        c if (c as u32) >= 0x2E80 => 1.0,
        c if c.is_uppercase() || c.is_ascii_digit() || c == 'm' || c == 'w' => 0.7,
        _ => 0.56,
    }
}

/// How many lines `title` takes at `size` dp in `room` dp, wrapped at spaces; a word wider than the room
/// breaks over as many lines as it needs. An estimate from [`advance`]. Pure.
pub fn title_lines(title: &str, size: f32, room: f32) -> usize {
    if !(room > 0.0 && size > 0.0) {
        return usize::MAX;
    }
    let width = |text: &str| text.chars().map(advance).sum::<f32>() * size;
    let space = advance(' ') * size;
    let (mut lines, mut used) = (0_usize, 0.0_f32);
    for word in title.split_whitespace() {
        let word_w = width(word);
        if used > 0.0 && used + space + word_w <= room {
            used += space + word_w;
            continue;
        }
        // A new line (or the first): a word wider than the room takes several.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let taken = (word_w / room).ceil().max(1.0) as usize;
        lines += taken;
        used = word_w - (taken - 1) as f32 * room;
    }
    lines.max(1)
}

/// The step of `steps` (largest first) a hero title takes in `room` dp: the largest at which it fits in two
/// lines, else the largest at which it fits in [`TITLE_MAX_LINES`], else the smallest (and an ellipsis ends
/// the last line). Pure.
pub fn title_step(title: &str, room: f32, steps: &[(f32, f32)]) -> (f32, f32) {
    let fallback = steps.last().copied().unwrap_or((DISPLAY.max_size, DISPLAY.line));
    [2, TITLE_MAX_LINES]
        .into_iter()
        .find_map(|lines| steps.iter().copied().find(|(size, _)| title_lines(title, *size, room) <= lines))
        .unwrap_or(fallback)
}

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
    fn a_short_title_keeps_the_largest_step() {
        assert_eq!(title_step("Mizu", 600.0, &TITLE_STEPS), TITLE_STEPS[0]);
        assert_eq!(title_step("Sera ai Navigli", 520.0, OBJECT_STEPS), OBJECT_STEPS[0]);
    }

    #[test]
    fn a_long_title_steps_down_to_stay_within_two_or_three_lines() {
        let title = "Yoru no Naviglio (Notte Lunga)";
        let (size, _) = title_step(title, 420.0, &TITLE_STEPS);
        assert!(size < HERO_TITLE, "{size}");
        assert!(title_lines(title, size, 420.0) <= 2);
        let longer = "Canzoni per il treno delle sei e mezza (Versione estesa dal vivo a Kyoto)";
        let (size, _) = title_step(longer, 360.0, OBJECT_STEPS);
        assert!(title_lines(longer, size, 360.0) <= TITLE_MAX_LINES, "{size}");
        assert_eq!(title_step(&"lunghissimo ".repeat(40), 300.0, OBJECT_STEPS), OBJECT_STEPS[3]);
    }

    #[test]
    fn the_line_estimate_wraps_at_spaces_and_breaks_long_words() {
        assert_eq!(title_lines("L Theme (Death Note)", 40.0, 2000.0), 1);
        assert_eq!(title_lines("L Theme (Death Note)", 40.0, 260.0), 2);
        assert_eq!(title_lines("Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 40.0, 200.0), 4);
        assert_eq!(title_lines("", 40.0, 200.0), 1);
        assert_eq!(title_lines("x", 40.0, 0.0), usize::MAX);
    }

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
