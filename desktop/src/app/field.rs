//! What is under everything (D-057): the colour of the room, and a new one flooding it from where the listener was.
//!
//! A change of world is one gesture: the new colour opens as a circle from the pointer, under the slabs, until it has
//! covered the window. Nothing else moves. With reduced motion the colour is simply there.

use std::time::Instant;

use gpui::{Bounds, Hsla, IntoElement, Pixels, Point, Styled, Window, canvas, fill, point, px, size};
use psytify_design::tokens::color::Rgba;
use psytify_design::tokens::motion::ease_out;

use crate::theme::raw;

/// How long the colour takes to reach the far corner, in ms.
pub const FLOOD_MS: u32 = 460;

/// A colour on its way.
#[derive(Clone, Copy, Debug)]
struct Flood {
    from: Rgba,
    at: Point<Pixels>,
    since: Instant,
}

/// The ground of the window.
pub struct Field {
    shown: Rgba,
    flood: Option<Flood>,
}

/// What to paint now: the colour that was there, and the circle of the new one while it opens.
pub struct Ground {
    pub base: Hsla,
    circle: Option<(Point<Pixels>, Pixels, Hsla)>,
}

impl Ground {
    /// The colour has settled: the edges of the pages may fade into it.
    pub fn still(&self) -> bool {
        self.circle.is_none()
    }

    /// The opening circle, to paint first in the window.
    pub fn paint(&self) -> Option<impl IntoElement + use<>> {
        let (centre, radius, color) = self.circle?;
        Some(
            canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    let bounds = Bounds::centered_at(centre, size(radius * 2.0, radius * 2.0));
                    window.paint_quad(fill(bounds, color).corner_radii(radius));
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

impl Field {
    pub fn new(room: Rgba) -> Self {
        Self { shown: room, flood: None }
    }

    /// The ground for a room of colour `room`: when it is a new one, it starts from the pointer, or from the middle of
    /// the window when the pointer is outside it. `ms` 0 changes it at once.
    pub fn follow(&mut self, room: Rgba, ms: u32, window: &mut Window) -> Ground {
        let now = Instant::now();
        let view = window.viewport_size();
        if room != self.shown {
            let from = self.shown;
            self.shown = room;
            let pointer = window.mouse_position();
            let inside = Bounds::new(point(px(0.0), px(0.0)), view).contains(&pointer);
            let at = if inside { pointer } else { point(view.width / 2.0, view.height / 2.0) };
            self.flood = (ms > 0).then_some(Flood { from, at, since: now });
        }
        let Some(flood) = self.flood else { return Ground { base: raw(self.shown), circle: None } };
        let elapsed = now.saturating_duration_since(flood.since).as_secs_f32() * 1000.0;
        if ms == 0 || elapsed >= ms as f32 {
            self.flood = None;
            return Ground { base: raw(self.shown), circle: None };
        }
        crate::motion::keep_running(window, true);
        let radius = reach(flood.at, view) * ease_out(elapsed / ms as f32);
        Ground { base: raw(flood.from), circle: Some((flood.at, radius, raw(self.shown))) }
    }
}

/// The distance from `at` to the farthest corner of the window.
fn reach(at: Point<Pixels>, view: gpui::Size<Pixels>) -> Pixels {
    let far = |along: Pixels, whole: Pixels| f32::from(along).max(f32::from(whole - along));
    px(far(at.x, view.width).hypot(far(at.y, view.height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flood_reaches_the_farthest_corner() {
        let view = size(px(300.0), px(400.0));
        assert_eq!(reach(point(px(0.0), px(0.0)), view), px(500.0));
        assert_eq!(reach(point(px(300.0), px(400.0)), view), px(500.0));
        assert_eq!(reach(point(px(150.0), px(200.0)), view), px(250.0));
    }
}
