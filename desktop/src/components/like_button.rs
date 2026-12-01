//! LikeButton: the heart IconButton («mi piace»). Liking fills it in two frames (`icon_heart_half`, then
//! `icon_heart_fill`) with a 1 AP pop on the second; unliking is a cut. Reduced motion: always a cut.

use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, canvas, div,
};
use psytify_design::sprite;
use psytify_design::tokens::color::ICON_ACTIVE;
use psytify_design::tokens::motion::SPRITE_FRAME_MIN_MS;

use super::control::OnClick;
use super::icon_button::{IconButton, OnStyle};
use crate::pixel::shape::paint_ap_dots;
use crate::theme::{Ap, col};

/// The fill frame shown at `elapsed` ms after a like: the half heart, then the full one with the pop, then
/// nothing (rest). Pure.
pub fn fill_frame(elapsed: Option<u32>) -> Option<(&'static str, bool)> {
    match elapsed? {
        ms if ms < SPRITE_FRAME_MIN_MS => Some((sprite::ICON_HEART_HALF, false)),
        ms if ms < 2 * SPRITE_FRAME_MIN_MS => Some((sprite::ICON_HEART_FILL, true)),
        _ => None,
    }
}

/// The pixel burst after a like: three stepped frames (`BURST_FRAME_MS` each, 150 ms in all) of 1 AP dots flying
/// outwards from the heart, eight in the first two frames and the four diagonals in the last. Offsets in AP
/// from the heart's centre; empty at rest. Pure.
pub fn burst_dots(elapsed: Option<u32>) -> &'static [(i32, i32)] {
    const NEAR: [(i32, i32); 8] = [(0, -7), (5, -5), (7, 0), (5, 5), (0, 7), (-5, 5), (-7, 0), (-5, -5)];
    const MID: [(i32, i32); 8] = [(0, -9), (7, -7), (9, 0), (7, 7), (0, 9), (-7, 7), (-9, 0), (-7, -7)];
    const FAR: [(i32, i32); 4] = [(11, -11), (11, 11), (-11, 11), (-11, -11)];
    match elapsed.map(|ms| ms / BURST_FRAME_MS) {
        Some(0) => &NEAR,
        Some(1) => &MID,
        Some(2) => &FAR,
        _ => &[],
    }
}

/// How long one burst frame lasts (three of them stay within `MOTION_BASE`).
const BURST_FRAME_MS: u32 = 50;

#[derive(IntoElement)]
pub struct LikeButton {
    id: ElementId,
    liked: bool,
    size: Option<f32>,
    on_click: Option<OnClick>,
}

impl LikeButton {
    pub fn new(id: impl Into<ElementId>, liked: bool) -> Self {
        Self { id: id.into(), liked, size: None, on_click: None }
    }

    pub fn size(mut self, dp: f32) -> Self {
        self.size = Some(dp);
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for LikeButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key =
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), SharedString::new_static("fill"));
        let elapsed = crate::motion::since_change(key, self.liked, 2 * SPRITE_FRAME_MIN_MS, window, cx);
        let frame = if self.liked { fill_frame(elapsed) } else { None };
        let burst = if self.liked { burst_dots(elapsed) } else { &[] };
        let (icon_on, pop) = frame.unwrap_or((sprite::ICON_HEART_FILL, false));
        let mut button = IconButton::new(self.id, sprite::ICON_HEART)
            .icon_on(icon_on)
            .on_style(OnStyle::Active)
            .selected(self.liked)
            .tooltip(if self.liked { "Rimuovi dai preferiti" } else { "Aggiungi ai preferiti" }, None);
        if let Some(size) = self.size {
            button = button.size(size);
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        let lift = if pop { Ap::of(window).one() } else { gpui::px(0.0) };
        let wrap = div().relative().top(-lift).child(button);
        if burst.is_empty() {
            return wrap;
        }
        // The dots are painted over the button, around the heart (they may leave its box for a moment).
        wrap.child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    paint_ap_dots(window, bounds, Ap::of(window), burst, col(ICON_ACTIVE));
                },
            )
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
    fn a_like_fills_in_two_frames_and_pops_on_the_second() {
        assert_eq!(fill_frame(None), None);
        assert_eq!(fill_frame(Some(0)), Some((sprite::ICON_HEART_HALF, false)));
        assert_eq!(fill_frame(Some(SPRITE_FRAME_MIN_MS)), Some((sprite::ICON_HEART_FILL, true)));
        assert_eq!(fill_frame(Some(2 * SPRITE_FRAME_MIN_MS)), None);
    }

    #[test]
    fn the_burst_flies_outwards_in_three_frames_and_is_gone_with_the_fill() {
        assert!(burst_dots(None).is_empty());
        let radius = |dots: &[(i32, i32)]| dots.iter().map(|&(x, y)| x.abs().max(y.abs())).max().unwrap_or(0);
        let (a, b, c) = (burst_dots(Some(0)), burst_dots(Some(50)), burst_dots(Some(100)));
        assert!(radius(a) < radius(b) && radius(b) < radius(c));
        assert!(c.len() < b.len(), "the last frame thins out");
        assert!(burst_dots(Some(2 * SPRITE_FRAME_MIN_MS)).is_empty(), "nothing once the fill is done");
        const { assert!(3 * BURST_FRAME_MS <= 2 * SPRITE_FRAME_MIN_MS) };
    }
}
