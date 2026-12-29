//! The clip in the whole window (D-057). With *Videoclip* chosen the sleeve on the turntable comes alive: it grows out of
//! its place until the clip has everything, the title bar and the player bar included. Between one clip and the next,
//! and for a song that has none, the turntable is what shows.
//!
//! On it the lights are down (`world::dim`) and there is nothing but the picture. The song's name is on a label in its
//! own colour for the first seconds; the controls are the window's own bars, which slide over it while the mouse moves
//! (`Shell::clip_controls`); the line being sung is at its foot when the lyrics' key is on.
//!
//! `StageView` says when and how much; this module is where things are, and how they look.

use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, IntoElement, ParentElement, Pixels, SharedString, Size, Styled, div, point, px,
};
use psytify_design::identity::lacquer::{CARD, KEY, LIP, POSTER, SECTION, THROW_CARD};

use crate::md::lacquer::standing;
use crate::theme::{DisplayText, TitleRoom, dp, fit_title, md, title_block};

/// How long the label stays on a clip that begins.
pub const LABEL_FOR: Duration = Duration::from_secs(6);
/// From the edges of the window to what is written on the clip.
const EDGE: f32 = 32.0;

/// Where the clip is between the sleeve (`t` 0) and the whole window (1). Pure.
pub fn grown(sleeve: Bounds<Pixels>, window: Size<Pixels>, t: f32) -> Bounds<Pixels> {
    let mix = |from: Pixels, to: Pixels| from + (to - from) * t.clamp(0.0, 1.0);
    let corner = point(mix(sleeve.origin.x, px(0.0)), mix(sleeve.origin.y, px(0.0)));
    let far = point(mix(sleeve.right(), window.width), mix(sleeve.bottom(), window.height));
    Bounds::from_corners(corner, far)
}

/// The song on its label, `shown` 0 (out of the window) to 1, in a window of `room` dp.
pub fn label(title: &str, artist: SharedString, room: (f32, f32), shown: f32, cx: &mut App) -> AnyElement {
    let look = crate::world::lit();
    let ink = md::c(look.planes.text);
    let width = (room.0 * 0.44).clamp(220.0, 760.0);
    let role = POSTER.at((room.1 * 0.085).clamp(30.0, 92.0));
    let (lines, size) =
        fit_title(title, role, TitleRoom { width, height: room.1 * 0.28, lines: 2, least: 24.0 }, cx);
    let lip = md::c(md::lerp(look.planes.room, look.planes.text, 0.42));
    let card = div()
        .px(dp(26.0))
        .pt(dp(20.0))
        .pb(dp(22.0))
        .rounded(dp(CARD))
        .bg(md::c(look.planes.room))
        .shadow(standing(THROW_CARD, LIP, lip, md::alpha(md::scheme().scrim, 0.4)))
        .flex()
        .flex_col()
        .gap(dp(8.0))
        .child(title_block(lines, size, width, ink, cx).w_auto())
        .child(div().max_w(dp(width)).truncate().display(SECTION).text_color(ink).child(artist));
    div()
        .absolute()
        .left(dp(EDGE - (1.0 - shown) * (width + 3.0 * EDGE)))
        .bottom(dp(EDGE))
        .child(card)
        .into_any_element()
}

/// The line being sung, `lift` dp over the foot of the window.
pub fn verse(text: SharedString, room: (f32, f32), lift: f32) -> AnyElement {
    let planes = md::planes();
    let line = div()
        .max_w(dp((room.0 - 2.0 * EDGE).min(1100.0)))
        .px(dp(20.0))
        .py(dp(10.0))
        .rounded(dp(KEY))
        .bg(md::alpha(planes.slab, 0.92))
        .display(SECTION.at((room.1 * 0.04).clamp(22.0, 46.0)))
        .text_color(md::c(planes.text))
        .text_center()
        .child(text);
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(dp(EDGE + lift))
        .flex()
        .justify_center()
        .child(line)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn the_clip_grows_from_the_sleeve_to_the_whole_window() {
        let sleeve = Bounds::new(point(px(200.0), px(150.0)), size(px(500.0), px(500.0)));
        let window = size(px(1440.0), px(900.0));
        assert_eq!(grown(sleeve, window, 0.0), sleeve);
        assert_eq!(grown(sleeve, window, 1.0), Bounds::new(point(px(0.0), px(0.0)), window));
        let half = grown(sleeve, window, 0.5);
        assert_eq!((half.origin.x, half.right()), (px(100.0), px(1070.0)));
        assert_eq!(grown(sleeve, window, 7.0).size, window, "never more than the window");
    }
}
