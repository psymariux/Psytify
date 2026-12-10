//! Separator: the one hairline of the identity (`identity::shape::HAIRLINE`, D-013): a whole number of device
//! pixels (one at scale 1), in `border` (`outline_variant`). Strong is kept for the edges of floating layers
//! and draws the lighter `outline`. Never faded, never indented.

use gpui::{App, IntoElement, RenderOnce, Styled, Window, div};

use crate::theme::hairline;
use crate::theme::md;

#[derive(IntoElement)]
pub struct Separator {
    vertical: bool,
    strong: bool,
}

impl Separator {
    pub fn horizontal() -> Self {
        Self { vertical: false, strong: false }
    }

    pub fn vertical() -> Self {
        Self { vertical: true, strong: false }
    }

    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
}

impl RenderOnce for Separator {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let color = md::c(if self.strong { scheme.outline } else { scheme.outline_variant });
        let line = div().flex_none().bg(color);
        let width = hairline(window);
        if self.vertical { line.w(width).h_full() } else { line.h(width).w_full() }
    }
}
