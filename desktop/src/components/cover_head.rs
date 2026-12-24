//! The head of a page (D-055): the cover whole in the page's top right corner, never written on, its light spilling
//! on the black beside it; the words on the left, on the sheet.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Corners, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    canvas, div,
};
use psytify_design::identity;
use psytify_design::tokens::motion::ease_out;

use crate::covers::{Beside, Covers};
use crate::md::paint::smooth_horizontal;
use crate::motion;
use crate::theme::{dp, md};

/// The cover's side: a share of the page, between these.
const SHARE: f32 = 0.38;
const SIDE: (f32, f32) = (208.0, 400.0);
/// Under this page width the buttons go below the cover.
pub const NARROW: f32 = 760.0;
/// The air between the words and the cover, and under the words.
pub const AIR: f32 = identity::space::S5;
/// How far the light reaches, as a share of the cover, and how strong it is.
pub const SPILL_SHARE: f32 = 0.25;
pub const SPILL: f32 = 0.35;
/// The black edge that slides off the cover when the page opens.
const REVEAL: Duration = Duration::from_millis(600);
/// How long the edge waits for a cover that is still arriving.
const PATIENCE: Duration = Duration::from_millis(1200);

/// The side of the cover on a page `page` dp wide. Pure.
pub fn side_for(page: f32) -> f32 {
    (page * SHARE).clamp(SIDE.0, SIDE.1).round()
}

/// The head: `art` at `side`, the light of `light`, and `body` over the whole area left of the cover, which lays
/// its own words out.
#[derive(IntoElement)]
pub struct CoverHead {
    key: SharedString,
    side: f32,
    margin: f32,
    art: AnyElement,
    light: Option<SharedString>,
    body: AnyElement,
    under: Option<AnyElement>,
}

impl CoverHead {
    /// `key` names what the page shows: a new one plays the entrance.
    pub fn new(
        key: impl Into<SharedString>,
        side: f32,
        margin: f32,
        art: impl IntoElement,
        body: impl IntoElement,
    ) -> Self {
        Self {
            key: key.into(),
            side,
            margin,
            art: art.into_any_element(),
            light: None,
            body: body.into_any_element(),
            under: None,
        }
    }

    /// The cover whose light falls beside the art.
    pub fn light(mut self, url: Option<SharedString>) -> Self {
        self.light = url;
        self
    }

    /// A row under the head, between the page's margins.
    pub fn under(mut self, row: Option<AnyElement>) -> Self {
        self.under = row;
        self
    }
}

/// The entrance of the head last opened. It is kept here and not on the element, which a list drops when the head
/// scrolls away: coming back to it is not an entrance.
struct Opened {
    key: SharedString,
    at: Instant,
    /// When its cover was there to be shown.
    shown: Option<Instant>,
}

thread_local! {
    static OPENED: RefCell<Option<Opened>> = const { RefCell::new(None) };
}

/// How much of the cover of `key` is uncovered, 0 to 1.
fn uncovered(key: &SharedString, ready: bool, now: Instant) -> f32 {
    OPENED.with_borrow_mut(|opened| {
        if opened.as_ref().is_none_or(|opened| opened.key != *key) {
            *opened = Some(Opened { key: key.clone(), at: now, shown: None });
        }
        let Some(opened) = opened else { return 1.0 };
        if opened.shown.is_none() && (ready || now.saturating_duration_since(opened.at) > PATIENCE) {
            opened.shown = Some(now);
        }
        let since = opened.shown.map_or(Duration::ZERO, |shown| now.saturating_duration_since(shown));
        ease_out((since.as_secs_f32() / REVEAL.as_secs_f32()).min(1.0))
    })
}

/// The light of the cover `url`, falling from its `beside` side: it fills its parent, strongest at the cover and
/// gone at the other end into `ground`.
pub fn spill(
    url: &str,
    beside: Beside,
    strength: f32,
    ground: gpui::Hsla,
    cx: &mut App,
) -> Option<AnyElement> {
    let image = Covers::art(url, cx)?.spill(beside);
    let light = canvas(
        |_, _, _| (),
        move |bounds: Bounds<gpui::Pixels>, (), window, _| {
            // An image that does not fit in the atlas leaves the ground.
            let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
        },
    )
    .size_full();
    let clear = gpui::Hsla { a: 0.0, ..ground };
    let shade = match beside {
        Beside::Left => smooth_horizontal(ground, clear, 12),
        Beside::Right => smooth_horizontal(clear, ground, 12),
    };
    let field = div().absolute().top_0().left_0().size_full();
    Some(
        div()
            .relative()
            .size_full()
            .child(field.opacity(strength.clamp(0.0, 1.0)).child(light))
            .child(div().absolute().top_0().left_0().size_full().child(shade))
            .into_any_element(),
    )
}

impl RenderOnce for CoverHead {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let side = self.side;
        let ready = self.light.as_ref().is_none_or(|url| Covers::art(url, cx).is_some());
        let t = if motion::reduced(cx) { 1.0 } else { uncovered(&self.key, ready, Instant::now()) };
        motion::keep_running(window, t < 1.0);
        let ground = md::window();
        let light =
            // A dp under the cover, so that no seam shows between them.
            self.light.and_then(|url| spill(&url, Beside::Left, SPILL * t, ground, cx)).map(|light| {
                div().absolute().top_0().right(dp(side - 1.0)).w(dp(side * SPILL_SHARE)).h_full().child(light)
            });
        let edge =
            (t < 1.0).then(|| div().absolute().top_0().left_0().h_full().w(dp(side * (1.0 - t))).bg(ground));
        let art = div()
            .absolute()
            .top_0()
            .right_0()
            .size(dp(side))
            .overflow_hidden()
            .child(self.art)
            .children(edge);
        let body =
            div().absolute().top_0().bottom_0().left(dp(self.margin)).right(dp(side + AIR)).child(self.body);
        let head = div()
            .relative()
            .flex_none()
            .w_full()
            .h(dp(side))
            .overflow_hidden()
            .children(light)
            .child(art)
            .child(body);
        let under = self.under.map(|row| div().px(dp(self.margin)).pt(dp(identity::space::S4)).child(row));
        div().flex_none().w_full().flex().flex_col().child(head).children(under)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cover_is_a_share_of_the_page_within_its_bounds() {
        assert_eq!(side_for(560.0), 213.0);
        assert_eq!(side_for(400.0), 208.0);
        assert_eq!(side_for(2000.0), 400.0);
    }

    #[test]
    fn the_entrance_waits_for_the_cover_and_plays_once() {
        let (key, t0) = (SharedString::from("entrance"), Instant::now());
        assert_eq!(uncovered(&key, false, t0), 0.0);
        assert_eq!(uncovered(&key, false, t0 + PATIENCE / 2), 0.0, "still arriving");
        let shown = t0 + PATIENCE / 2;
        assert_eq!(uncovered(&key, true, shown), 0.0);
        let half = uncovered(&key, true, shown + REVEAL / 2);
        assert!(half > 0.5 && half < 1.0, "{half}");
        assert_eq!(uncovered(&key, true, shown + REVEAL), 1.0);
        assert_eq!(uncovered(&key, true, shown + REVEAL * 90), 1.0, "scrolling back to it is no entrance");
        let other = SharedString::from("another page");
        assert_eq!(uncovered(&other, false, shown), 0.0);
        assert_eq!(uncovered(&other, false, shown + PATIENCE * 2), 0.0);
        assert_eq!(uncovered(&other, false, shown + PATIENCE * 2 + REVEAL), 1.0, "a cover that never came");
    }
}
