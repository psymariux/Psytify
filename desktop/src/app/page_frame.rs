//! What every page keeps of the v2 frame (desktop v2 §2, §3): the [`Frame`] measured from its real width,
//! the page enter in progress and the zoom its list was measured at.
//!
//! A page renders [`PageFrame::measure`] behind its content (a `canvas` that reads the width once per draw
//! and reports a new frame on the next tick), calls [`PageFrame::begin`] at the top of `render` (ends a
//! finished enter, asks for frames while one runs, says whether the zoom changed so the page can remeasure
//! its list) and wraps each section in [`PageFrame::wrap`]. `Shell::page_shown` starts the enter with
//! [`PageFrame::enter`].

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, IntoElement, ListState, ParentElement, Styled, WeakEntity, Window, canvas, div,
};

use crate::components::frame::Frame;
use psytify_design::tokens::motion::MOTION_BASE;

use crate::md::lacquer::{Place, slice};
use crate::motion::{self, Enter};
use crate::theme::{Ap, dp, to_dp, zoom};

/// How many items a landing staggers (the rest share the last step).
const LANDING_ITEMS: u32 = 8;

/// The place of row `ix` in the slab it shares with the rows next to it that `on_slab` accepts. Pure.
fn place_in<R>(rows: &[R], ix: usize, on_slab: impl Fn(&R) -> bool) -> Place {
    let near = |at: Option<usize>| at.and_then(|at| rows.get(at)).is_some_and(&on_slab);
    Place { first: !near(ix.checked_sub(1)), last: !near(ix.checked_add(1)) }
}

#[derive(Clone, Copy, Debug)]
pub struct PageFrame {
    pub frame: Frame,
    enter: Option<Enter>,
    /// The content just landed after a load: its first rows fade in, one step apart.
    landing: Option<Instant>,
    /// A tab or filter just swapped the rows: they cross-fade in.
    swap: Option<Instant>,
    /// The zoom the page's list measured its rows at.
    zoom: f32,
}

impl Default for PageFrame {
    fn default() -> Self {
        Self { frame: Frame::default(), enter: None, landing: None, swap: None, zoom: zoom() }
    }
}

impl PageFrame {
    /// The canvas margin each side, in dp.
    pub fn margin(&self) -> f32 {
        self.frame.margin
    }

    /// The page comes into view: its sections enter, rising unless it came from Back or Forward.
    pub fn enter(&mut self, rise: bool, cx: &App) {
        self.enter = Enter::begin(rise, cx);
    }

    /// The content has just replaced its skeleton: the first rows fade in staggered (the page enter would be over by
    /// now). Never for rows scrolled into view later. A cut with reduced motion.
    pub fn land(&mut self, cx: &App) {
        self.enter = None;
        self.landing = (!motion::reduced(cx)).then(Instant::now);
    }

    /// A tab or filter swapped the rows: they cross-fade in `MOTION_BASE`. A cut with reduced motion.
    pub fn swapped(&mut self, cx: &App) {
        self.swap = (!motion::reduced(cx)).then(Instant::now);
    }

    /// At the top of `render`: drops a finished enter, asks for the next frame while one runs, and remeasures
    /// `list` (rows off screen kept their old height) when the zoom changed since the last draw.
    pub fn begin(&mut self, window: &Window, list: Option<&ListState>) {
        let now = Instant::now();
        if self.enter.is_some_and(|enter| !enter.running(now)) {
            self.enter = None;
        }
        if self.landing.is_some_and(|start| !motion::land_running(start, now, MOTION_BASE, LANDING_ITEMS)) {
            self.landing = None;
        }
        if self.swap.is_some_and(|start| {
            now.saturating_duration_since(start).as_millis() >= u128::from(MOTION_BASE.ms)
        }) {
            self.swap = None;
        }
        motion::keep_running(window, self.enter.is_some() || self.landing.is_some() || self.swap.is_some());
        let zoom = zoom();
        if (zoom - self.zoom).abs() > f32::EPSILON {
            self.zoom = zoom;
            if let Some(list) = list {
                list.remeasure();
            }
        }
    }

    /// Section `section` in its enter move (as it is once the enter is over).
    pub fn wrap(&self, element: AnyElement, section: usize, window: &Window) -> AnyElement {
        match self.enter {
            Some(enter) => enter.wrap(element, section, Ap::of(window), Instant::now()),
            None => element,
        }
    }

    /// Row `ix` of the list fading in after a load (nothing once the landing is over, so scrolling never
    /// replays it) and cross-fading after a tab swap.
    pub fn fade(&self, element: AnyElement, ix: usize) -> AnyElement {
        let now = Instant::now();
        let mut opacity = 1.0;
        if let Some(start) = self.landing {
            opacity = motion::land(start, ix, now, MOTION_BASE, 0, LANDING_ITEMS).1;
        }
        if let Some(start) = self.swap {
            let t = now.saturating_duration_since(start).as_secs_f32() * 1000.0 / MOTION_BASE.ms as f32;
            opacity *= psytify_design::tokens::motion::ease_out(t.clamp(0.0, 1.0));
        }
        if opacity >= 1.0 {
            return element;
        }
        div().opacity(opacity).child(element).into_any_element()
    }

    /// The width probe: behind the content, it reads the page width at every draw and hands a changed frame
    /// to `set` on the next tick (one frame late, never in the middle of a draw).
    pub fn measure<V: 'static>(
        &self,
        entity: WeakEntity<V>,
        set: fn(&mut V, Frame, &mut Context<V>),
    ) -> impl IntoElement {
        let current = self.frame;
        canvas(
            move |bounds, window, cx| {
                let frame = Frame::of(to_dp(bounds.size.width), to_dp(window.viewport_size().width));
                if frame != current {
                    cx.defer(move |cx| {
                        entity.update(cx, |this, cx| set(this, frame, cx)).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// A row of a list that lies on a slab between the page's margins (`md::lacquer::slice`).
    pub fn slice(&self, place: Place, row: impl IntoElement) -> AnyElement {
        div().w_full().px(dp(self.frame.margin)).child(slice(place, row)).into_any_element()
    }

    /// Row `ix` of a page whose rows are of many kinds: those `on_slab` says lie on one, and all the ones in a row share
    /// it.
    pub fn slab_row<R>(
        &self,
        rows: &[R],
        ix: usize,
        on_slab: impl Fn(&R) -> bool,
        row: impl IntoElement,
    ) -> AnyElement {
        self.slice(place_in(rows, ix, on_slab), row)
    }

    /// Content laid at the frame margin.
    pub fn inset(&self, content: impl IntoElement) -> gpui::Div {
        div().w_full().px(dp(self.frame.margin)).child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_next_to_each_other_share_a_slab() {
        // Two rows, a title, a row alone.
        let rows = ["row", "row", "title", "row"];
        let place = |ix| place_in(&rows, ix, |kind| *kind == "row");
        assert_eq!(place(0), Place { first: true, last: false });
        assert_eq!(place(1), Place { first: false, last: true });
        assert_eq!(place(3), Place { first: true, last: true });
    }
}
