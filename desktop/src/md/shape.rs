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

use gpui::{App, Bounds, Canvas, FocusHandle, Hsla, Pixels, Styled, Window, canvas, px};

use psytify_design::identity;

use crate::theme::md as scheme_md;

fn fill_parent<T: 'static>(canvas: Canvas<T>) -> Canvas<T> {
    canvas.absolute().top(px(0.0)).left(px(0.0)).size_full()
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
