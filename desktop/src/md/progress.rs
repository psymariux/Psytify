//! Material progress: the circular indeterminate indicator (the reference design's `CircularProgressIndicator`) and the
//! playing bars that mark the current track in a list. Both are painted on a canvas and ask for their next
//! step through `md::anim` only while they are painted and motion is not reduced; reduced, they hold still.

use gpui::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, RenderOnce, Styled, Window, canvas, fill, point, px,
};

use super::anim::{MotionClock, request_refresh};
use crate::components::indicators::PlayState;
use crate::theme::{dp, md};

/// The spinner's default side in dp.
pub const SPINNER: f32 = 20.0;
/// The bars' side in dp.
pub const BARS: f32 = 16.0;
/// The spinner's step (30 fps) and the bars' (15 fps).
const SPINNER_STEP_MS: u64 = 33;
const BARS_STEP_MS: u64 = 66;
/// One turn of the spinner's head and one grow-shrink of its arc.
const TURN_MS: u64 = 1400;
const BREATH_MS: u64 = 2800;

/// The clock's phase in ms, or `None` (held still) with reduced motion, before the clock exists, or while the
/// window is not the active one (as the old sprites did: a background window does not animate).
fn phase(window: &Window, cx: &App) -> Option<u64> {
    if !window.is_window_active() {
        return None;
    }
    cx.try_global::<MotionClock>().filter(|clock| !clock.reduce_motion()).map(MotionClock::elapsed_ms)
}

/// The arc at `ms`: start angle and sweep in degrees. Pure.
pub fn spinner_arc(ms: Option<u64>) -> (f32, f32) {
    let Some(ms) = ms else { return (-90.0, 270.0) };
    let turn = (ms % TURN_MS) as f32 / TURN_MS as f32 * 360.0;
    let breath = (ms % BREATH_MS) as f32 / BREATH_MS as f32;
    // Grows from 20 to 280 degrees and back, smoothly.
    let sweep = 20.0 + 260.0 * (0.5 - 0.5 * (breath * std::f32::consts::TAU).cos());
    (turn - 90.0, sweep)
}

/// Paints the spinner in `bounds` and schedules its next step.
pub fn paint_spinner(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &mut App) {
    let ms = phase(window, cx);
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let stroke = (side / 9.0).max(2.0);
    let radius = (side - stroke) / 2.0;
    let (cx0, cy0) = (
        f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0,
        f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0,
    );
    let (start, sweep) = spinner_arc(ms);
    let at = |deg: f32| {
        let rad = deg.to_radians();
        point(px(cx0 + radius * rad.cos()), px(cy0 + radius * rad.sin()))
    };
    let mut path = PathBuilder::stroke(px(stroke));
    path.move_to(at(start));
    path.arc_to(point(px(radius), px(radius)), px(0.0), sweep > 180.0, true, at(start + sweep));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
    if ms.is_some() {
        request_refresh(window, cx, SPINNER_STEP_MS);
    }
}

/// The three bar heights (0..=1) at `ms`; `None` (paused or reduced) gives the resting heights. Pure.
pub fn bar_heights(ms: Option<u64>) -> [f32; 3] {
    let Some(ms) = ms else { return [0.45, 0.8, 0.6] };
    let step = ms as f32 / 100.0;
    let wave = |speed: f32, offset: f32| 0.3 + 0.7 * (0.5 + 0.5 * (step * speed + offset).sin());
    [wave(0.9, 0.0), wave(1.3, 2.1), wave(0.7, 4.2)]
}

/// The bars at the sound's own levels (low, middle, high); a quiet passage keeps a stub. Pure.
pub fn heard_heights(levels: [f32; 3]) -> [f32; 3] {
    levels.map(|level| 0.2 + 0.8 * level.clamp(0.0, 1.0))
}

/// Paints the playing bars (or the spinner while buffering) in `bounds`.
pub fn paint_state(bounds: Bounds<Pixels>, state: PlayState, window: &mut Window, cx: &mut App) {
    let (ms, color) = match state {
        PlayState::Buffering => return paint_spinner(bounds, md::primary(), window, cx),
        PlayState::Playing => (phase(window, cx), md::primary()),
        PlayState::Paused => (None, md::on_surface_variant()),
    };
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let bar = side / 5.0;
    let (x0, bottom) = (
        f32::from(bounds.origin.x) + (f32::from(bounds.size.width) - side) / 2.0,
        f32::from(bounds.origin.y) + (f32::from(bounds.size.height) + side) / 2.0,
    );
    // The real sound when this device plays it (D-054); another device's playback keeps the drawn wave.
    let heights = match ms.and_then(|_| psytify_core::player::level::levels()) {
        Some(levels) => heard_heights(levels),
        None => bar_heights(ms),
    };
    for (ix, height) in heights.into_iter().enumerate() {
        let h = (side * height).max(bar);
        let x = x0 + bar * 2.0 * ix as f32;
        window.paint_quad(
            fill(Bounds::new(point(px(x), px(bottom - h)), gpui::size(px(bar), px(h))), color)
                .corner_radii(px(bar / 2.0)),
        );
    }
    if ms.is_some() {
        request_refresh(window, cx, BARS_STEP_MS);
    }
}

/// The circular indeterminate indicator.
#[derive(IntoElement)]
pub struct Spinner {
    side: f32,
    color: Option<Hsla>,
}

impl Spinner {
    pub fn new() -> Self {
        Self { side: SPINNER, color: None }
    }

    pub fn side(mut self, side: f32) -> Self {
        self.side = side;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(md::primary);
        canvas(|_, _, _| (), move |bounds, (), window, cx| paint_spinner(bounds, color, window, cx))
            .size(dp(self.side))
            .flex_none()
    }
}

/// The playing bars of a row (the playing track), paused bars, or the spinner while it loads.
#[derive(IntoElement)]
pub struct Bars {
    state: PlayState,
    side: f32,
}

impl Bars {
    pub fn new(state: PlayState) -> Self {
        Self { state, side: BARS }
    }

    pub fn side(mut self, side: f32) -> Self {
        self.side = side;
        self
    }
}

impl RenderOnce for Bars {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let state = self.state;
        canvas(|_, _, _| (), move |bounds, (), window, cx| paint_state(bounds, state, window, cx))
            .size(dp(self.side))
            .flex_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_holds_the_shapes_still() {
        assert_eq!(spinner_arc(None), (-90.0, 270.0));
        assert_eq!(bar_heights(None), bar_heights(None));
    }

    #[test]
    fn the_arc_breathes_inside_its_limits_and_the_bars_stay_in_range() {
        for ms in (0..6000).step_by(37) {
            let (_, sweep) = spinner_arc(Some(ms));
            assert!((19.9..=280.1).contains(&sweep), "{sweep}");
            assert!(bar_heights(Some(ms)).iter().all(|h| (0.29..=1.01).contains(h)));
        }
        assert_eq!(heard_heights([0.0, 1.0, 7.0]), [0.2, 1.0, 1.0]);
        assert_ne!(bar_heights(Some(0)), bar_heights(Some(BARS_STEP_MS)), "the bars move every step");
    }
}
