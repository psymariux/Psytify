//! Painting helpers of the Material screens: the reference design's smoothstep scrims (`smoothScrimBrush`, many stops so
//! no band shows), approximated in GPUI by stacking two-stop linear gradients along the smoothstep curve.

use gpui::{Div, Hsla, ParentElement, Styled, div, linear_color_stop, linear_gradient};

/// Smoothstep: the curve of the reference design's scrims.
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (gpui::Rgba::from(a), gpui::Rgba::from(b));
    let l = |x: f32, y: f32| x + (y - x) * t;
    gpui::Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }.into()
}

/// A vertical scrim from `top` to `bottom`, eased with smoothstep over `steps` segments (each one a linear
/// gradient between two samples of the curve). It fills its parent.
pub fn smooth_vertical(top: Hsla, bottom: Hsla, steps: u32) -> Div {
    let steps = steps.max(1);
    let mut column = div().size_full().flex().flex_col();
    for i in 0..steps {
        let (t0, t1) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
        let (c0, c1) = (mix(top, bottom, smoothstep(t0)), mix(top, bottom, smoothstep(t1)));
        column = column.child(div().flex_1().w_full().bg(linear_gradient(
            180.0,
            linear_color_stop(c0, 0.0),
            linear_color_stop(c1, 1.0),
        )));
    }
    column
}

/// A horizontal scrim from `left` to `right`, eased with smoothstep over `steps` segments, as
/// [`smooth_vertical`]. It fills its parent.
pub fn smooth_horizontal(left: Hsla, right: Hsla, steps: u32) -> Div {
    let steps = steps.max(1);
    let mut row = div().size_full().flex();
    for i in 0..steps {
        let (t0, t1) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
        let (c0, c1) = (mix(left, right, smoothstep(t0)), mix(left, right, smoothstep(t1)));
        row = row.child(div().flex_1().h_full().bg(linear_gradient(
            90.0,
            linear_color_stop(c0, 0.0),
            linear_color_stop(c1, 1.0),
        )));
    }
    row
}

/// [`smooth_vertical`] made of `steps` solid bands instead of gradients: a solid quad is the cheapest thing to
/// fill, and a software renderer pays for a gradient on every pixel of every redraw. Enough bands and a dim
/// colour keep the steps invisible. It fills its parent.
pub fn banded_vertical(top: Hsla, bottom: Hsla, steps: u32) -> Div {
    let steps = steps.max(1);
    div().size_full().flex().flex_col().children((0..steps).map(|i| {
        let t = (i as f32 + 0.5) / steps as f32;
        div().flex_1().w_full().bg(mix(top, bottom, smoothstep(t)))
    }))
}

/// Rounds a panel's corners whatever its content paints (GPUI clips to rectangles): four small pieces of the
/// window colour laid over the corners, `edge` dp onto the gutter, whose inner edge has `radius`. Only the
/// corners are painted (a frame around the whole panel made every redraw fill its full area again, which a
/// software renderer pays for on every frame). It takes no mouse events. The gutter must be at least `edge`.
pub fn corner_mask(radius: f32, edge: f32, window: Hsla) -> Div {
    use gpui::px;

    use crate::theme::dp;
    let side = dp(radius + edge);
    let (edge, outer) = (dp(edge), dp(radius + edge));
    let piece = || div().absolute().size(side).border_color(window);
    div()
        .absolute()
        .top(-edge)
        .left(-edge)
        .right(-edge)
        .bottom(-edge)
        .child(piece().top(px(0.)).left(px(0.)).border_t(edge).border_l(edge).rounded_tl(outer))
        .child(piece().top(px(0.)).right(px(0.)).border_t(edge).border_r(edge).rounded_tr(outer))
        .child(piece().bottom(px(0.)).left(px(0.)).border_b(edge).border_l(edge).rounded_bl(outer))
        .child(piece().bottom(px(0.)).right(px(0.)).border_b(edge).border_r(edge).rounded_br(outer))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_scrim_curve_starts_flat_and_ends_flat() {
        assert_eq!(super::smoothstep(0.0), 0.0);
        assert_eq!(super::smoothstep(1.0), 1.0);
        assert!((super::smoothstep(0.5) - 0.5).abs() < 1e-6);
        assert!(super::smoothstep(0.1) < 0.1);
    }
}
