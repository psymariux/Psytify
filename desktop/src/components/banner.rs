//! Banner: the wide picture behind an artist's head. The cover's small texture is stretched to the banner's
//! width (square, cropped at the centre), which blurs it for free; a flat dark scrim keeps the text over it
//! readable. Without a picture the banner is the accent's container colour. Nothing is computed per frame:
//! the store hands over a ready texture.

use gpui::{
    Bounds, ContentMask, Corners, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    canvas, div, point, px, size,
};

use crate::covers::Covers;
use crate::theme::md;

/// The scrim over the picture (flat black, no gradient).
const SCRIM: f32 = 0.5;

#[derive(IntoElement)]
pub struct Banner {
    url: Option<SharedString>,
    height: f32,
    radius: f32,
}

impl Banner {
    /// A banner `height` dp tall with its top corners rounded by `radius` dp.
    pub fn new(url: Option<SharedString>, height: f32, radius: f32) -> Self {
        Self { url, height, radius }
    }
}

impl RenderOnce for Banner {
    fn render(self, _: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let scheme = md::scheme();
        let art = self.url.as_deref().and_then(|url| Covers::art(url, cx));
        let radius = crate::theme::dp(self.radius);
        let base = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(crate::theme::dp(self.height))
            .rounded_t(radius)
            .overflow_hidden()
            .bg(md::c(scheme.primary_container));
        let Some(art) = art else { return base.into_any_element() };
        let picture = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _| {
                let side = bounds.size.width.max(bounds.size.height);
                let top = bounds.origin.y + (bounds.size.height - side) / 2.0;
                let square = Bounds::new(point(bounds.origin.x, top), size(side, side));
                let image = art.for_device_px(0.0);
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let _ = window.paint_image(square, square, Corners::all(px(0.0)), image, 0, false);
                });
            },
        )
        .absolute()
        .size_full();
        base.child(picture)
            .child(div().absolute().size_full().bg(gpui::black().opacity(SCRIM)))
            .into_any_element()
    }
}
