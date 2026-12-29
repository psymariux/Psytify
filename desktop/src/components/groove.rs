//! *Il solco*, drawn (D-055): the shape of a song as bars, what is played in the action colour of the song's world.
//! Where nothing is carved yet there is a thin line, so the line becomes the song while its audio arrives.

use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, canvas, div, fill,
    point, px, size,
};
use psytify_core::player::solco::{self, BINS, Solco};
use uuid::Uuid;

use crate::theme::{dp, md};

/// How a groove is drawn.
#[derive(Clone, Copy)]
pub struct GroovePaint {
    /// The least and the greatest height of a bar, in dp.
    pub heights: (f32, f32),
    /// The played share, 0 to 1.
    pub value: f32,
    /// How strong the sound is now (0 to 1): the bar under the playhead stands at it.
    pub live: Option<f32>,
    /// With nothing to play the line is dimmed.
    pub disabled: bool,
    /// No easing (reduced motion).
    pub still: bool,
    /// The part already played, and the rest.
    pub colors: (Hsla, Hsla),
}

/// The bars of a line `width` device pixels wide with `pitch` wished between them: how many, and the pitch in
/// whole device pixels, so every bar is as crisp as its neighbour. Pure.
fn bars(width: f32, pitch: f32) -> (usize, f32) {
    #[allow(clippy::cast_precision_loss)]
    let pitch = pitch.round().max(2.0).max((width / BINS as f32).ceil());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (width / pitch).floor().max(0.0) as usize;
    (count, pitch)
}

/// Paints `groove` in `bounds`, centred on its middle.
pub fn paint_groove(window: &mut Window, bounds: Bounds<Pixels>, groove: Option<&Solco>, paint: GroovePaint) {
    let scale = window.scale_factor();
    let dev = |length: Pixels| (f32::from(length) * scale).round();
    let (x0, width) = (dev(bounds.origin.x), dev(bounds.size.width));
    let middle = dev(bounds.origin.y + bounds.size.height / 2.0);
    let (count, pitch) = bars(width, dev(dp(PITCH)));
    if count == 0 {
        return;
    }
    let thick = (pitch * 0.55).round().max(1.0);
    let (played, rest) = if paint.disabled {
        (paint.colors.1.opacity(0.6), paint.colors.1.opacity(0.5))
    } else {
        paint.colors
    };
    let heights = groove.map_or_else(|| vec![None; count], |groove| groove.heights(count, paint.still));
    let (least, most) = (paint.heights.0, paint.heights.1);
    #[allow(clippy::cast_precision_loss)]
    let head = paint.value.clamp(0.0, 1.0) * count as f32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let head_ix = (head as usize).min(count - 1);
    let mut quad = |from: f32, wide: f32, tall: f32, color: Hsla| {
        let tall = (tall / 2.0).round().max(1.0) * 2.0;
        let at = Bounds::new(
            point(px((x0 + from) / scale), px((middle - tall / 2.0) / scale)),
            size(px(wide / scale), px(tall / scale)),
        );
        let radius = px(wide.min(tall).min(thick) / 2.0 / scale);
        window.paint_quad(fill(at, color).corner_radii(radius));
    };
    let line = dev(dp(LINE)).max(1.0);
    let mut ix = 0;
    while ix < count {
        #[allow(clippy::cast_precision_loss)]
        let from = ix as f32 * pitch;
        let is_head = ix == head_ix && paint.value > 0.0;
        let color = if ix < head_ix || is_head { played } else { rest };
        match (heights[ix], paint.live.filter(|_| is_head)) {
            (_, Some(live)) => quad(from, thick, dev(dp(least + (most - least) * live)), color),
            (Some(height), None) => quad(from, thick, dev(dp((most * height).max(least))), color),
            (None, None) => {
                // A run of stretches not carved yet, on one side of the playhead, is one thin line.
                let mut end = ix + 1;
                while !is_head
                    && end < count
                    && heights[end].is_none()
                    && end != head_ix
                    && (end < head_ix) == (ix < head_ix)
                {
                    end += 1;
                }
                #[allow(clippy::cast_precision_loss)]
                let wide = if end == count { width - from } else { (end - ix) as f32 * pitch };
                quad(from, wide, line, color);
                ix = end;
                continue;
            }
        }
        ix += 1;
    }
}

/// The distance between two bars, and the height of the line where nothing is carved, in dp.
const PITCH: f32 = 4.0;
const LINE: f32 = 2.0;
/// The bars of a groove in a list.
const IN_LIST: (f32, f32) = (2.0, 20.0);

/// The groove of a song in a list: carved if it was ever heard, a thin line otherwise.
#[derive(IntoElement)]
pub struct Groove {
    track: Uuid,
    width: f32,
    bare: bool,
}

impl Groove {
    pub fn new(track: Uuid, width: f32) -> Self {
        Self { track, width, bare: true }
    }

    /// Draws nothing, not even the line, for a song never heard.
    pub fn only_if_heard(mut self) -> Self {
        self.bare = false;
        self
    }
}

impl RenderOnce for Groove {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let groove = solco::of(self.track);
        let still = crate::motion::reduced(cx);
        let rest = md::c(md::planes().rest);
        let field = div().flex_none().w(dp(self.width)).h(dp(IN_LIST.1));
        if groove.is_none() && !self.bare {
            return field;
        }
        field.child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let colors = (rest, rest);
                    let paint = GroovePaint {
                        heights: IN_LIST,
                        value: 0.0,
                        live: None,
                        disabled: false,
                        still,
                        colors,
                    };
                    paint_groove(window, bounds, groove.as_deref(), paint);
                },
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_whole_pixels_apart_and_never_more_than_the_stretches() {
        assert_eq!(bars(600.0, 3.0), (200, 3.0));
        assert_eq!(bars(601.0, 4.6), (120, 5.0));
        let (count, pitch) = bars(4000.0, 3.0);
        assert!(count <= BINS && pitch == 9.0, "{count} {pitch}");
        assert_eq!(bars(0.0, 3.0).0, 0);
    }
}
