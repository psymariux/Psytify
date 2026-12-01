//! The Psytify logo (the lava-lamp P, `design/assets/brand/`) where the reference design shows its own: the mark and
//! the wordmark in their colours. GPUI rasterises an SVG image at its intrinsic size, so the files are given
//! a large `width`/`height` once (a crisp source for any size the UI draws them at); the result is cached for
//! the process, never rebuilt per frame.

use std::sync::{Arc, OnceLock};

use gpui::{Image, ImageFormat};

const MARK: &str = include_str!("../../../design/assets/brand/psytify-mark.svg");
const MARK_SMALL: &str = include_str!("../../../design/assets/brand/psytify-mark-small.svg");
const WORDMARK: &str = include_str!("../../../design/assets/brand/psytify-wordmark-on-dark.svg");

/// Raster side of the mark, in pixels (enough for the 160 dp splash at scale 2).
const MARK_PX: u32 = 384;
/// Raster side of the small-size mark (title bar, 24 dp up to scale 4): a source near the drawn size
/// keeps the edges clean, the sampler does not mip-map a 384 px image down to 36.
const MARK_SMALL_PX: u32 = 96;
/// Raster height of the wordmark (its width follows the 531.98 x 167.08 view box).
const WORDMARK_H: u32 = 160;

/// `svg` with an explicit raster size, put on its root element.
fn sized(svg: &str, width: u32, height: u32) -> Vec<u8> {
    svg.replacen("<svg ", &format!("<svg width=\"{width}\" height=\"{height}\" "), 1).into_bytes()
}

/// The coloured mark (square).
pub fn mark() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Svg, sized(MARK, MARK_PX, MARK_PX)))).clone()
}

/// The mark's small-size drawing (simplified for 16 to 32 dp), rasterised near that size.
pub fn mark_small() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            Arc::new(Image::from_bytes(ImageFormat::Svg, sized(MARK_SMALL, MARK_SMALL_PX, MARK_SMALL_PX)))
        })
        .clone()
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
    fn the_logo_gets_a_raster_size_once() {
        let svg = String::from_utf8(super::sized(super::MARK, 10, 20)).unwrap_or_default();
        assert!(svg.starts_with("<svg width=\"10\" height=\"20\" xmlns"), "{}", &svg[..60.min(svg.len())]);
        assert_eq!(svg.matches("<svg ").count(), 1);
    }
}
