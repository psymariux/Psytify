//! What a heart does when it is pressed («mi piace»): it jumps, with eight dots flying off it in the action colour. The
//! heart itself is an [`IconButton`], wherever it is; taking the like back empties it at once. Reduced motion: only the
//! fill.

use gpui::{
    App, Bounds, ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, canvas,
    div, fill, point, px, size,
};
use psytify_design::tokens::motion::ease_out;

use super::icon_button::IconButton;
use crate::theme::{dp, md};

/// How long the jump lasts, in ms, and how high it is, in dp.
const JUMP_MS: u32 = 380;
const JUMP: f32 = 3.0;
/// The dots: how many, how far they start and end from the heart, and how large they are, in dp.
const DOTS: u8 = 8;
const REACH: (f32, f32) = (8.0, 19.0);
const DOT: f32 = 4.0;

/// How high the heart is `t` of the way through the jump (0 to 1): up fast, down softly. Pure.
fn height(t: f32) -> f32 {
    JUMP * (std::f32::consts::PI * ease_out(t.clamp(0.0, 1.0))).sin()
}

/// How far from the heart a dot is, and how large, `t` of the way. Pure.
fn dot(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (REACH.0 + (REACH.1 - REACH.0) * ease_out(t), DOT * (1.0 - t * t))
}

/// A heart that answers.
#[derive(IntoElement)]
pub struct Heart {
    key: ElementId,
    liked: bool,
    button: IconButton,
    color: Hsla,
}

impl Heart {
    /// `button` is the heart, already lit when `liked`; `key` names it in the window.
    pub fn new(key: impl Into<ElementId>, liked: bool, button: IconButton) -> Self {
        Self { key: key.into(), liked, button, color: md::primary() }
    }

    /// The dots in the action colour of another world: the player's is the song's.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }
}

fn paint_dots(bounds: Bounds<Pixels>, t: f32, color: Hsla, window: &mut Window) {
    let (far, across) = dot(t);
    let centre = bounds.center();
    for i in 0..DOTS {
        let (sin, cos) = (std::f32::consts::TAU * (f32::from(i) + 0.5) / f32::from(DOTS)).sin_cos();
        let at = point(centre.x + dp(far * cos), centre.y + dp(far * sin));
        let side = dp(across);
        window.paint_quad(fill(Bounds::centered_at(at, size(side, side)), color).corner_radii(side / 2.0));
    }
}

impl RenderOnce for Heart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::from((self.key, "jump"));
        let elapsed = crate::motion::since_change(key, self.liked, JUMP_MS, window, cx);
        let t = elapsed.filter(|_| self.liked).map(|ms| ms as f32 / JUMP_MS as f32);
        let wrap = div().relative().flex_none().top(t.map_or(px(0.0), |t| -dp(height(t)))).child(self.button);
        let Some(t) = t else { return wrap };
        let color = self.color;
        // The dots are painted over the button and leave its box for a moment.
        wrap.child(
            canvas(|_, _, _| (), move |bounds, (), window, _| paint_dots(bounds, t, color, window))
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heart_leaves_the_ground_and_comes_back() {
        assert!(height(0.0).abs() < 1e-4 && height(1.0).abs() < 1e-4);
        assert!(height(0.3) > JUMP * 0.8);
        assert!((0..=20).all(|i| height(i as f32 / 20.0) >= -1e-4));
    }

    #[test]
    fn the_dots_fly_off_and_vanish() {
        assert_eq!(dot(0.0), (REACH.0, DOT));
        assert_eq!(dot(1.0), (REACH.1, 0.0));
        assert!(dot(0.5).0 > REACH.0 && dot(0.5).1 < DOT);
    }
}
