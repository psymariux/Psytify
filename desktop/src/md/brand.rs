//! The Psytify logo (the lava-lamp P, `design/assets/brand/`) where the reference design shows its own. In the app the
//! mark is the mono drawing (`psytify-mark-mono*.svg`, one colour, allowed on themed surfaces by `LOGO.md`) painted as a
//! mask like an icon, in the scheme's text colour: the interface keeps one colour family and the gradient mark stays on
//! the launcher icon and the store assets. The wordmark below is still the coloured one; nothing draws it yet.

use std::sync::{Arc, OnceLock};

use gpui::{Image, ImageFormat};

use super::icons::{Glyph, Icon};
use crate::theme::md;

const MARK: Glyph = Glyph::from_static(
    "brand/psytify-mark-mono",
    include_bytes!("../../../design/assets/brand/psytify-mark-mono.svg"),
);
const MARK_SMALL: Glyph = Glyph::from_static(
    "brand/psytify-mark-mono-small",
    include_bytes!("../../../design/assets/brand/psytify-mark-mono-small.svg"),
);
const WORDMARK: &str = include_str!("../../../design/assets/brand/psytify-wordmark-on-dark.svg");

/// Raster height of the wordmark (its width follows the 531.98 x 167.08 view box).
const WORDMARK_H: u32 = 160;

/// `svg` with an explicit raster size, put on its root element.
fn sized(svg: &str, width: u32, height: u32) -> Vec<u8> {
    svg.replacen("<svg ", &format!("<svg width=\"{width}\" height=\"{height}\" "), 1).into_bytes()
}

/// The mono mark, `side` dp square, in the scheme's text colour (`on_surface`).
pub fn mark(side: f32) -> Icon {
    Icon::new(MARK, md::c(md::scheme().on_surface)).size(side)
}

/// The mark's small-size drawing (simplified for 16 to 32 dp), `side` dp square, in the text colour.
pub fn mark_small(side: f32) -> Icon {
    Icon::new(MARK_SMALL, md::c(md::scheme().on_surface)).size(side)
}

/// The coloured wordmark for dark backgrounds; width over height.
pub const WORDMARK_RATIO: f32 = 531.98 / 167.08;

pub fn wordmark() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            let width = (WORDMARK_H as f32 * WORDMARK_RATIO).round() as u32;
            Arc::new(Image::from_bytes(ImageFormat::Svg, sized(WORDMARK, width, WORDMARK_H)))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_wordmark_gets_a_raster_size_once() {
        let svg = String::from_utf8(super::sized(super::WORDMARK, 10, 20)).unwrap_or_default();
        assert!(svg.starts_with("<svg width=\"10\" height=\"20\" xmlns"), "{}", &svg[..60.min(svg.len())]);
        assert_eq!(svg.matches("<svg ").count(), 1);
    }

    #[test]
    fn the_mono_marks_are_one_colour_svgs() {
        for svg in [
            include_str!("../../../design/assets/brand/psytify-mark-mono.svg"),
            include_str!("../../../design/assets/brand/psytify-mark-mono-small.svg"),
        ] {
            assert!(svg.starts_with("<svg"));
            assert!(svg.contains("currentColor") && !svg.contains("Gradient"));
        }
    }
}
