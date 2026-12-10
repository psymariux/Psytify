//! Shapes once on the art-pixel grid, now drawn the Material way (rounded corners, real circles, no hard
//! ledges) so every screen that still calls them matches the reference design. The grid helpers stay for the tests: notched corners (`NOTCH_1`, `NOTCH_2`), 1 AP border, hard ledge
//! and focus ring. Everything is made of solid rectangles (no radius, no curves): each
//! bordo cade su un pixel fisico intero, a qualunque scala.
//!
//! Measures are computed in physical pixels (`Ap::device` per AP) and converted back to logical ones only
//! at the end, so the geometry does not accumulate floating-point errors.
//!
//! A notch of `n` AP takes from the corner the staircase of `n` rows: row `r` (from 0) loses `n - r` AP per
//! side. With a 1 AP border the inner fill has notch `n - 1`: for `NOTCH_1` the border covers
//! `(1,0)` and `(0,1)` and the fill starts at `(1,1)`.

use gpui::{App, Bounds, Canvas, FocusHandle, Hsla, Pixels, Styled, Window, canvas, fill, point, px, size};

use psytify_design::identity;

use crate::theme::md as scheme_md;
use crate::theme::{Ap, hairline};

/// Rettangolo in pixel fisici.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dev {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Dev {
    fn of(bounds: Bounds<Pixels>, scale: f32) -> Self {
        let x0 = (f32::from(bounds.origin.x) * scale).round();
        let y0 = (f32::from(bounds.origin.y) * scale).round();
        let x1 = ((f32::from(bounds.origin.x) + f32::from(bounds.size.width)) * scale).round();
        let y1 = ((f32::from(bounds.origin.y) + f32::from(bounds.size.height)) * scale).round();
        Self { x: x0, y: y0, w: (x1 - x0).max(0.0), h: (y1 - y0).max(0.0) }
    }

    fn paint(self, window: &mut Window, scale: f32, color: Hsla) {
        if self.w <= 0.0 || self.h <= 0.0 || color.a <= 0.0 {
            return;
        }
        let bounds = Bounds::new(
            point(px(self.x / scale), px(self.y / scale)),
            size(px(self.w / scale), px(self.h / scale)),
        );
        window.paint_quad(fill(bounds, color));
    }
}

/// Horizontal segments (x0, x1) per band of rows (y0, y1) of an octagon with notch `n`.
fn octagon_rows(r: Dev, n: u32, ap: f32) -> Vec<(f32, f32, f32, f32)> {
    let n = n as f32;
    // The notch cannot eat more than half a side.
    let cut = |steps: f32| steps.min((r.w / ap / 2.0).floor()).min((r.h / ap / 2.0).floor());
    let n = cut(n);
    let mut rows = Vec::with_capacity(2 * n as usize + 1);
    for i in 0..n as u32 {
        let inset = (n - i as f32) * ap;
        rows.push((r.y + i as f32 * ap, r.y + (i as f32 + 1.0) * ap, r.x + inset, r.x + r.w - inset));
    }
    rows.push((r.y + n * ap, r.y + r.h - n * ap, r.x, r.x + r.w));
    for i in (0..n as u32).rev() {
        let inset = (n - i as f32) * ap;
        rows.push((
            r.y + r.h - (i as f32 + 1.0) * ap,
            r.y + r.h - i as f32 * ap,
            r.x + inset,
            r.x + r.w - inset,
        ));
    }
    rows
}

fn fill_octagon(window: &mut Window, scale: f32, r: Dev, n: u32, ap: f32, color: Hsla) {
    for (y0, y1, x0, x1) in octagon_rows(r, n, ap) {
        Dev { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }.paint(window, scale, color);
    }
}

/// The corner radius (dp) that stands for a notch of `n`: 0, `shape::S` or `shape::M` (D-013).
pub fn radius(n: u32) -> f32 {
    match n {
        0 => identity::shape::NONE,
        1 => identity::shape::S,
        _ => identity::shape::M,
    }
}

/// Riempie la forma a tacca `n` dentro `bounds`.
pub fn paint_notch_fill(window: &mut Window, bounds: Bounds<Pixels>, n: u32, ap: Ap, color: Hsla) {
    // Material: the notch becomes a rounded corner.
    window.paint_quad(fill(bounds, color).corner_radii(crate::theme::r(radius(n))));
    let _ = ap;
}

/// 1 AP outline that follows the notch `n` (inside `bounds`), without fill.
pub fn paint_notch_ring(window: &mut Window, bounds: Bounds<Pixels>, n: u32, ap: Ap, color: Hsla) {
    window.paint_quad(
        gpui::outline(bounds, color, gpui::BorderStyle::Solid)
            .border_widths(hairline(window))
            .corner_radii(crate::theme::r(radius(n))),
    );
    let _ = ap;
}

/// Fill and 1 AP border together (either one may be missing).
pub fn paint_notch_box(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    n: u32,
    ap: Ap,
    fill_color: Option<Hsla>,
    border: Option<Hsla>,
) {
    let _ = ap;
    let mut quad = fill(bounds, fill_color.unwrap_or(gpui::transparent_black()))
        .corner_radii(crate::theme::r(radius(n)));
    if let Some(border) = border {
        quad = quad.border_widths(hairline(window)).border_color(border);
    }
    window.paint_quad(quad);
}

/// Hard ledge: the shape moved by (1, 1) AP, but only the part the body does not cover, so a
/// body without fill (secondary button) does not let the ledge show inside itself.
pub fn paint_ledge(window: &mut Window, bounds: Bounds<Pixels>, n: u32, ap: Ap, color: Hsla) {
    paint_offset_shadow(window, bounds, n, ap, 1, color);
}

/// Hard shadow (blur 0) moved by `k` AP down and to the right: the buttons' ledge (k = 1)
/// e l'ombra di menu, dialoghi e toast (`SHADOW_FLOAT_OFFSET`, k = 2).
pub fn paint_offset_shadow(window: &mut Window, bounds: Bounds<Pixels>, n: u32, ap: Ap, k: u32, color: Hsla) {
    // Material surfaces are flat here: no hard ledges or offset shadows.
    let _ = (window, bounds, n, ap, k, color);
}

fn fill_parent<T: 'static>(canvas: Canvas<T>) -> Canvas<T> {
    canvas.absolute().top(px(0.0)).left(px(0.0)).size_full()
}

/// Notched body (fill and/or 1 AP border) that fills the parent (which must be `relative`).
pub fn notch_box(n: u32, fill_color: Option<Hsla>, border: Option<Hsla>) -> Canvas<()> {
    fill_parent(canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let ap = Ap::of(window);
            paint_notch_box(window, bounds, n, ap, fill_color, border);
        },
    ))
}

/// Hard ledge under the parent.
pub fn ledge(n: u32, color: Hsla) -> Canvas<()> {
    fill_parent(canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let ap = Ap::of(window);
            paint_ledge(window, bounds, n, ap, color);
        },
    ))
}

/// Hard shadow of `k` AP behind the parent (floating layers).
pub fn hard_shadow(n: u32, k: u32, color: Hsla) -> Canvas<()> {
    fill_parent(canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let ap = Ap::of(window);
            paint_offset_shadow(window, bounds, n, ap, k, color);
        },
    ))
}

/// A one-hairline border on all four sides (the colour is set by the caller).
pub fn hairline_border<E: Styled>(element: E, width: Pixels) -> E {
    element.border_t(width).border_r(width).border_b(width).border_l(width)
}

/// The focus ring colour: the scheme's accent (`primary`), the one role the accent has besides selection.
fn ring_color() -> Hsla {
    scheme_md::primary()
}

/// A ring of `FOCUS_W` dp inside `bounds`, with the outer corner radius `radius` dp.
fn paint_ring(window: &mut Window, bounds: Bounds<Pixels>, radius: f32, color: Hsla) {
    // A pill or circle asks for `ROUND` (1000): the quad's corners are clamped to half its shorter side, or
    // the outline is not drawn at all.
    let half = bounds.size.width.min(bounds.size.height) / 2.0;
    window.paint_quad(
        gpui::outline(bounds, color, gpui::BorderStyle::Solid)
            .border_widths(crate::theme::r(identity::shape::FOCUS_W))
            .corner_radii(crate::theme::r(radius).min(half)),
    );
}

/// How far the outset ring reaches beyond the control: the gap plus the ring's own width.
fn reach() -> Pixels {
    crate::theme::r(identity::shape::FOCUS_GAP + identity::shape::FOCUS_W)
}

/// "Keyboard only" outset focus ring (D-013): `FOCUS_W` dp of accent, `FOCUS_GAP` dp away from the parent,
/// concentric with a parent of corner radius `radius` dp (`shape::S`, `shape::ROUND`...). Painted only if
/// `handle` has focus and the last input was the keyboard; the decision is taken at draw time. The parent
/// must not clip its children.
pub fn focus_ring(radius: f32, handle: FocusHandle) -> Canvas<()> {
    let out = reach();
    let outer = radius + identity::shape::FOCUS_GAP + identity::shape::FOCUS_W;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _: &mut App| {
            if !(handle.is_focused(window) && window.last_input_was_keyboard()) {
                return;
            }
            paint_ring(window, bounds, outer, ring_color());
        },
    )
    .absolute()
    .top(-out)
    .left(-out)
    .right(-out)
    .bottom(-out)
}

/// As [`focus_ring`] but always on (gallery: shows the "focused" state without the keyboard).
pub fn static_ring(radius: f32) -> Canvas<()> {
    let out = reach();
    let outer = radius + identity::shape::FOCUS_GAP + identity::shape::FOCUS_W;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _: &mut App| paint_ring(window, bounds, outer, ring_color()),
    )
    .absolute()
    .top(-out)
    .left(-out)
    .right(-out)
    .bottom(-out)
}

/// Inset focus ring (rows and navigation items, never clipped by a scrolling container): `FOCUS_W` dp inside
/// the parent, whose corner radius is `radius` dp. With `force` it is always shown (gallery), otherwise only
/// with keyboard focus.
pub fn inset_ring(radius: f32, handle: FocusHandle, force: bool) -> Canvas<()> {
    fill_parent(canvas(
        |_, _, _| (),
        move |bounds, (), window, _: &mut App| {
            if !(force || (handle.is_focused(window) && window.last_input_was_keyboard())) {
                return;
            }
            paint_ring(window, bounds, radius, ring_color());
        },
    ))
}

/// 50 % checkerboard dither of 1 AP squares (disabled fields, unavailable covers).
pub fn dither(color: Hsla) -> Canvas<()> {
    fill_parent(canvas(
        |_, _, _| (),
        move |bounds, (), window, _: &mut App| {
            let ap = Ap::of(window);
            let d = ap.device as f32;
            let r = Dev::of(bounds, ap.scale);
            let (cols, rows) = ((r.w / d).ceil() as u32, (r.h / d).ceil() as u32);
            for row in 0..rows {
                for c in 0..cols {
                    if (row + c) % 2 == 0 {
                        let x = r.x + c as f32 * d;
                        let y = r.y + row as f32 * d;
                        Dev { x, y, w: d.min(r.x + r.w - x), h: d.min(r.y + r.h - y) }
                            .paint(window, ap.scale, color);
                    }
                }
            }
        },
    ))
}

/// The 2 x 2 ordered-dither (Bayer) threshold of a cell: the order in which cells change in a dissolve.
pub fn bayer2(col: u32, row: u32) -> u8 {
    [[0, 2], [3, 1]][(row % 2) as usize][(col % 2) as usize]
}

/// At most this many dissolve cells along a side: a big slot uses cells of several AP.
const VEIL_CELLS: f32 = 40.0;

/// The ordered-dither veil of a dissolve: `covered` of every 4 cells (0..=4, in Bayer order) painted in
/// `color` over `bounds`, whose corners are rounded by `radius` (a cell whose centre is outside the rounded
/// shape is left out, so a round cover or clip never grows square corners while it dissolves). Cells are whole
/// APs, a few AP wide on a large slot so a frame stays cheap.
pub fn paint_dither_veil(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    ap: Ap,
    covered: u8,
    color: Hsla,
    radius: Pixels,
) {
    if covered == 0 {
        return;
    }
    let r = Dev::of(bounds, ap.scale);
    let unit = ap.device.max(1) as f32;
    let per = (r.w.max(r.h) / unit / VEIL_CELLS).ceil().max(1.0);
    let d = unit * per;
    let radius = f32::from(radius) * ap.scale;
    // Whole cells over a bounded slot: the counts are small.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cols, rows) = ((r.w / d).ceil() as u32, (r.h / d).ceil() as u32);
    for row in 0..rows {
        for c in 0..cols {
            if bayer2(c, row) < covered.min(4) {
                let x = r.x + c as f32 * d;
                let y = r.y + row as f32 * d;
                let cell = Dev { x, y, w: d.min(r.x + r.w - x), h: d.min(r.y + r.h - y) };
                if inside_rounded(cell.x + cell.w / 2.0 - r.x, cell.y + cell.h / 2.0 - r.y, r.w, r.h, radius)
                {
                    cell.paint(window, ap.scale, color);
                }
            }
        }
    }
}

/// The point (`x`, `y`) of a `w` x `h` box lies inside the box with its corners rounded by `radius`. Pure.
fn inside_rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> bool {
    let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let dx = (radius - x).max(x - (w - radius)).max(0.0);
    let dy = (radius - y).max(y - (h - radius)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

/// 1 AP squares at `dots` (offsets in AP from the centre of `bounds`): the like burst. Each dot sits on whole
/// physical pixels.
pub fn paint_ap_dots(window: &mut Window, bounds: Bounds<Pixels>, ap: Ap, dots: &[(i32, i32)], color: Hsla) {
    let r = Dev::of(bounds, ap.scale);
    let d = ap.device.max(1) as f32;
    let (cx, cy) = ((r.x + r.w / 2.0).round(), (r.y + r.h / 2.0).round());
    for &(dx, dy) in dots {
        Dev { x: cx + dx as f32 * d - d / 2.0, y: cy + dy as f32 * d - d / 2.0, w: d, h: d }
            .paint(window, ap.scale, color);
    }
}

/// Steps of a skeleton sweep and the time of each, then a rest of `SWEEP_REST` steps with nothing moving.
pub const SWEEP_STEPS: u32 = 12;
pub const SWEEP_STEP_MS: u64 = 100;
const SWEEP_REST: u32 = 3;
/// At most this many sweep cells along a side (like the dissolve veil).
const SWEEP_CELLS: f32 = 24.0;

/// The skeleton sweep at `elapsed_ms`: the band's step (`None` while it rests) and the ms left to the next step.
pub fn sweep_step(elapsed_ms: u64) -> (Option<u32>, u64) {
    let period = SWEEP_STEP_MS * u64::from(SWEEP_STEPS + SWEEP_REST);
    let t = elapsed_ms % period;
    // At most `SWEEP_STEPS + SWEEP_REST`: the cast is exact.
    #[allow(clippy::cast_possible_truncation)]
    let step = (t / SWEEP_STEP_MS) as u32;
    ((step < SWEEP_STEPS).then_some(step), SWEEP_STEP_MS - t % SWEEP_STEP_MS)
}

/// Whether the cell (`col`, `row`) of a `cols` x `rows` block is under the sweep band at `step` (of
/// `SWEEP_STEPS`): a diagonal band running from the top-left to the bottom-right, its leading edge stippled on
/// every other column. Pure.
pub fn sweep_hit(col: u32, row: u32, cols: u32, rows: u32, step: u32) -> bool {
    let span = cols + rows;
    let width = (span / 4).max(2);
    let front = (u64::from(step) * u64::from(span + width) / u64::from(SWEEP_STEPS)) as u32;
    let d = col + row;
    if d >= front || d + width < front {
        return false;
    }
    // The leading edge (d = front - 1) is a stipple, the rest of the band is solid.
    d + 1 < front || col.is_multiple_of(2)
}

/// Paints the skeleton sweep band of `step` over `bounds` in `color`, in cells of a few AP.
pub fn paint_sweep(window: &mut Window, bounds: Bounds<Pixels>, ap: Ap, step: u32, color: Hsla) {
    let r = Dev::of(bounds, ap.scale);
    let unit = ap.device.max(1) as f32;
    let per = (r.w.max(r.h) / unit / SWEEP_CELLS).ceil().max(1.0);
    let d = unit * per;
    // Whole cells over a bounded block: the counts are small.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cols, rows) = ((r.w / d).ceil() as u32, (r.h / d).ceil() as u32);
    for row in 0..rows {
        for c in 0..cols {
            if sweep_hit(c, row, cols, rows, step) {
                let x = r.x + c as f32 * d;
                let y = r.y + row as f32 * d;
                Dev { x, y, w: d.min(r.x + r.w - x), h: d.min(r.y + r.h - y) }.paint(window, ap.scale, color);
            }
        }
    }
}

/// Una fascia di celle AP: `rows` righe da `row`, `width` celle da `col`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSpan {
    pub row: u32,
    pub rows: u32,
    pub col: u32,
    pub width: u32,
}

/// The first AP inside the circle of `cells` AP in diameter, on row `row`: a cell is inside if its
/// centre lies in the circle (`MASK_PIXEL_CIRCLE`). Always at least the central cell, so a
/// tiny circle does not vanish.
fn circle_first(cells: u32, row: u32) -> u32 {
    let r = cells as f32 / 2.0;
    let dy = row as f32 + 0.5 - r;
    let half = (r * r - dy * dy).max(0.0).sqrt();
    let first = (r - half - 0.5).ceil().max(0.0) as u32;
    first.min((cells.saturating_sub(1)) / 2)
}

/// Le fasce di un cerchio rasterizzato a risoluzione AP (`MASK_PIXEL_CIRCLE`): bordi a gradini di 1 AP,
/// symmetric on both axes. Consecutive rows of the same width join into a single band.
pub fn circle_spans(cells: u32) -> Vec<CellSpan> {
    let mut spans: Vec<CellSpan> = Vec::new();
    for row in 0..cells {
        let col = circle_first(cells, row);
        let width = cells - 2 * col;
        match spans.last_mut() {
            Some(last) if last.col == col && last.row + last.rows == row => last.rows += 1,
            _ => spans.push(CellSpan { row, rows: 1, col, width }),
        }
    }
    spans
}

/// The 1 AP outline of the circle of [`circle_spans`]: the inside cells that touch (sideways) a cell
/// outside. One or two bands per row.
pub fn circle_ring(cells: u32) -> Vec<CellSpan> {
    let first = |row: i64| -> u32 {
        if row < 0 || row >= i64::from(cells) {
            cells / 2 + cells % 2
        } else {
            circle_first(cells, row as u32)
        }
    };
    let mut ring = Vec::new();
    for row in 0..cells {
        let col = circle_first(cells, row);
        let width = cells - 2 * col;
        // The cells of this row that lie outside the neighbouring rows are edge; and the first and the last.
        let inner = first(i64::from(row) - 1).max(first(i64::from(row) + 1)).max(col + 1);
        let edge = (inner - col).min(width.div_ceil(2));
        if 2 * edge >= width {
            ring.push(CellSpan { row, rows: 1, col, width });
        } else {
            ring.push(CellSpan { row, rows: 1, col, width: edge });
            ring.push(CellSpan { row, rows: 1, col: col + width - edge, width: edge });
        }
    }
    ring
}

/// The square in physical pixels on which the circle sits: how many whole AP cells fit and where it starts
/// (centred, the leftover divided down).
fn circle_grid(bounds: Bounds<Pixels>, ap: Ap) -> (Dev, u32) {
    let r = Dev::of(bounds, ap.scale);
    let d = ap.device as f32;
    let side = r.w.min(r.h);
    let cells = (side / d).floor().max(0.0) as u32;
    let used = cells as f32 * d;
    let x = r.x + ((r.w - used) / 2.0).floor();
    let y = r.y + ((r.h - used) / 2.0).floor();
    (Dev { x, y, w: used, h: used }, cells)
}

fn span_rect(grid: Dev, span: CellSpan, d: f32) -> Dev {
    Dev {
        x: grid.x + span.col as f32 * d,
        y: grid.y + span.row as f32 * d,
        w: span.width as f32 * d,
        h: span.rows as f32 * d,
    }
}

/// Le fasce del cerchio dentro `bounds` in pixel logici (allineate ai pixel fisici): servono da maschera
/// to paint a photo in the circle.
pub fn circle_masks(bounds: Bounds<Pixels>, ap: Ap) -> Vec<Bounds<Pixels>> {
    let (grid, cells) = circle_grid(bounds, ap);
    let d = ap.device as f32;
    circle_spans(cells)
        .into_iter()
        .map(|span| {
            let r = span_rect(grid, span, d);
            Bounds::new(
                point(px(r.x / ap.scale), px(r.y / ap.scale)),
                size(px(r.w / ap.scale), px(r.h / ap.scale)),
            )
        })
        .collect()
}

/// Fills the pixel circle inside `bounds`.
pub fn paint_circle_fill(window: &mut Window, bounds: Bounds<Pixels>, ap: Ap, color: Hsla) {
    let _ = ap;
    let side = bounds.size.width.min(bounds.size.height);
    window.paint_quad(
        fill(Bounds::centered_at(bounds.center(), size(side, side)), color).corner_radii(side / 2.0),
    );
}

/// Il contorno di 1 AP del cerchio pixel dentro `bounds`.
pub fn paint_circle_ring(window: &mut Window, bounds: Bounds<Pixels>, ap: Ap, color: Hsla) {
    let _ = ap;
    let side = bounds.size.width.min(bounds.size.height);
    window.paint_quad(
        gpui::outline(
            Bounds::centered_at(bounds.center(), size(side, side)),
            color,
            gpui::BorderStyle::Solid,
        )
        .corner_radii(side / 2.0),
    );
}

/// Outline of the pixel circle that fills the parent (hover frame of an ArtistTile, ring of
/// focus).
pub fn circle_outline(color: Hsla) -> Canvas<()> {
    fill_parent(canvas(
        |_, _, _| (),
        move |bounds, (), window, _: &mut App| paint_circle_ring(window, bounds, Ap::of(window), color),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skeleton_sweep_moves_a_diagonal_band_and_then_rests() {
        // The band is empty at the start, crosses the block and has left it by the last step.
        let hits = |step: u32| {
            (0..10)
                .flat_map(|row| (0..10).map(move |c| (c, row)))
                .filter(|&(c, r)| sweep_hit(c, r, 10, 10, step))
                .count()
        };
        assert_eq!(hits(0), 0);
        assert!(hits(5) > 0 && hits(6) > 0);
        assert_eq!(hits(SWEEP_STEPS), 0, "past the last step nothing is lit");
        // The band is diagonal: the top-left corner is lit before the bottom-right one.
        let first = (0..SWEEP_STEPS).find(|&s| sweep_hit(1, 0, 10, 10, s));
        let last = (0..SWEEP_STEPS).find(|&s| sweep_hit(9, 9, 10, 10, s));
        assert!(first < last, "{first:?} before {last:?}");
        // The timing: twelve 100 ms steps, then a 300 ms rest, and it starts again.
        assert_eq!(sweep_step(0), (Some(0), 100));
        assert_eq!(sweep_step(250), (Some(2), 50));
        assert_eq!(sweep_step(1200), (None, 100));
        assert_eq!(sweep_step(1500), (Some(0), 100));
    }

    #[test]
    fn a_rounded_slot_leaves_its_corners_out_of_the_veil() {
        // A 100 x 60 box with 20 round corners: the middle and the straight edges are in, the very corner is out.
        assert!(inside_rounded(50.0, 30.0, 100.0, 60.0, 20.0));
        assert!(inside_rounded(2.0, 30.0, 100.0, 60.0, 20.0), "a straight edge");
        assert!(!inside_rounded(1.0, 1.0, 100.0, 60.0, 20.0), "the top-left corner");
        assert!(!inside_rounded(99.0, 59.0, 100.0, 60.0, 20.0), "the bottom-right corner");
        assert!(inside_rounded(6.0, 6.0, 100.0, 60.0, 20.0), "inside the arc");
        // No radius: every point of the box is in; a radius larger than the box is clamped.
        assert!(inside_rounded(0.0, 0.0, 100.0, 60.0, 0.0));
        assert!(inside_rounded(50.0, 30.0, 100.0, 60.0, 500.0));
    }

    #[test]
    fn the_dissolve_covers_one_more_quarter_of_the_cells_per_frame() {
        let mut thresholds: Vec<u8> =
            (0..2).flat_map(|row| (0..2).map(move |col| bayer2(col, row))).collect();
        thresholds.sort_unstable();
        assert_eq!(thresholds, vec![0, 1, 2, 3], "each frame changes a different quarter");
        assert_eq!(bayer2(0, 0), bayer2(2, 2), "the pattern repeats every 2 cells");
    }

    fn cells_of(spans: &[CellSpan]) -> std::collections::HashSet<(u32, u32)> {
        let mut set = std::collections::HashSet::new();
        for s in spans {
            for row in s.row..s.row + s.rows {
                for col in s.col..s.col + s.width {
                    set.insert((col, row));
                }
            }
        }
        set
    }

    #[test]
    fn the_pixel_circle_is_symmetric_and_close_to_a_disc() {
        for cells in [8, 15, 16, 48, 80] {
            let inside = cells_of(&circle_spans(cells));
            for &(x, y) in &inside {
                assert!(inside.contains(&(cells - 1 - x, y)) && inside.contains(&(x, cells - 1 - y)));
                assert!(inside.contains(&(y, x)), "simmetrico sulla diagonale ({cells})");
            }
            let disc = std::f32::consts::PI * (cells as f32 / 2.0).powi(2);
            let error = (inside.len() as f32 - disc).abs() / disc;
            assert!(error < 0.08, "{cells} celle: {} contro {disc}", inside.len());
            // The middle row is full, the first is not.
            let middle =
                circle_spans(cells).into_iter().find(|s| s.row <= cells / 2 && cells / 2 < s.row + s.rows);
            assert_eq!(middle.map(|s| s.width), Some(cells));
            assert!(circle_spans(cells)[0].width < cells);
        }
    }

    #[test]
    fn rows_of_the_same_width_are_merged() {
        let spans = circle_spans(48);
        assert!(spans.len() < 48, "le righe uguali al centro sono una fascia sola");
        assert_eq!(spans.iter().map(|s| s.rows).sum::<u32>(), 48);
        assert!(spans.windows(2).all(|w| w[0].col != w[1].col));
    }

    #[test]
    fn the_ring_is_the_inside_cells_that_touch_the_outside() {
        let cells = 20;
        let inside = cells_of(&circle_spans(cells));
        let ring = cells_of(&circle_ring(cells));
        for (x, y) in inside.iter().copied() {
            let out = |dx: i64, dy: i64| {
                let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                nx < 0 || ny < 0 || !inside.contains(&(nx as u32, ny as u32))
            };
            let edge = out(-1, 0) || out(1, 0) || out(0, -1) || out(0, 1);
            assert_eq!(ring.contains(&(x, y)), edge, "cella ({x}, {y})");
        }
    }

    #[test]
    fn a_tiny_circle_keeps_its_centre() {
        assert_eq!(cells_of(&circle_spans(1)).len(), 1);
        assert!(!cells_of(&circle_spans(2)).is_empty());
        assert!(circle_spans(0).is_empty());
    }

    fn rect(w: f32, h: f32) -> Dev {
        Dev { x: 0.0, y: 0.0, w, h }
    }

    /// Area coperta dalle fasce di un ottagono.
    fn area(rows: &[(f32, f32, f32, f32)]) -> f32 {
        rows.iter().map(|(y0, y1, x0, x1)| (y1 - y0) * (x1 - x0)).sum()
    }

    #[test]
    fn notch_one_removes_exactly_the_four_corner_pixels() {
        let d = 2.0;
        let rows = octagon_rows(rect(20.0, 20.0), 1, d);
        assert_eq!(area(&rows), 20.0 * 20.0 - 4.0 * d * d);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn notch_two_removes_a_two_step_staircase_per_corner() {
        let d = 3.0;
        let rows = octagon_rows(rect(30.0, 30.0), 2, d);
        // Per angolo: 2 + 1 pixel d'arte tolti.
        assert_eq!(area(&rows), 30.0 * 30.0 - 4.0 * 3.0 * d * d);
    }

    #[test]
    fn notch_never_eats_more_than_half_the_side() {
        let rows = octagon_rows(rect(12.0, 12.0), 8, 2.0);
        assert!(area(&rows) > 0.0);
        assert!(rows.iter().all(|(y0, y1, x0, x1)| y1 >= y0 && x1 >= x0));
    }

    #[test]
    fn zero_notch_is_a_plain_rectangle() {
        let rows = octagon_rows(rect(16.0, 8.0), 0, 2.0);
        assert_eq!(rows, vec![(0.0, 8.0, 0.0, 16.0)]);
    }
}
