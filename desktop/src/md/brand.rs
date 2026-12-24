//! The Psytify logo (R3 Kiku, `design/assets/brand/`): headphones over a ribbon fringe, a closed listening eye. In the
//! app the mark is the mono drawing (`psytify-mark-mono*.svg`, one colour, allowed on themed surfaces by `LOGO.md`)
//! painted as a mask like an icon, in the scheme's text colour. The wordmark below is the one for dark backgrounds
//! (light mark and letters, the warm accent on the tittle); nothing draws it yet.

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
/// The three-layer mark (headphones, fringe, eye) in one colour each, for the opening animation.
const MARK_LAYERED: &str = include_str!("../../../design/assets/brand/psytify-mark.svg");
/// The DJ's small mark: the character on its own ground (`design/tools/dj.py`, D-049).
const DJ_ICON: &[u8] = include_bytes!("../../../design/assets/brand/psytify-dj-icon.png");
/// The DJ's character with nothing behind it: listening, and speaking.
const DJ_LISTENING: &[u8] = include_bytes!("../../../design/assets/brand/psytify-dj-listening.png");
const DJ_SPEAKING: &[u8] = include_bytes!("../../../design/assets/brand/psytify-dj-speaking.png");

fn png(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

/// The DJ's small square mark.
pub fn dj_icon() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| png(DJ_ICON)).clone()
}

/// The DJ's character: its mouth is open only while its voice is really playing (`speaking`).
pub fn dj_character(speaking: bool) -> Arc<Image> {
    static LISTENING: OnceLock<Arc<Image>> = OnceLock::new();
    static SPEAKING: OnceLock<Arc<Image>> = OnceLock::new();
    if speaking {
        SPEAKING.get_or_init(|| png(DJ_SPEAKING)).clone()
    } else {
        LISTENING.get_or_init(|| png(DJ_LISTENING)).clone()
    }
}

/// Raster height of the wordmark (its width follows the 762.3 x 240 view box).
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
pub const WORDMARK_RATIO: f32 = 762.3 / 240.0;

pub fn wordmark() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            let width = (WORDMARK_H as f32 * WORDMARK_RATIO).round() as u32;
            Arc::new(Image::from_bytes(ImageFormat::Svg, sized(WORDMARK, width, WORDMARK_H)))
        })
        .clone()
}

/// The mono mark's glyph: the full drawing, or the small one (16 to 31 px).
pub fn glyph(small: bool) -> Glyph {
    if small { MARK_SMALL } else { MARK }
}

/// The mark's layers, drawn one after the other by the opening animation: the headphones, the fringe and the eye.
pub const LAYERS: usize = 3;

/// The layers as mono glyphs (`fill="currentColor"`, same 128 view box, so they stack exactly).
pub fn mark_layers() -> [Glyph; LAYERS] {
    static DATA: OnceLock<[Vec<u8>; LAYERS]> = OnceLock::new();
    const KEYS: [&str; LAYERS] =
        ["brand/psytify-mark-layer-0", "brand/psytify-mark-layer-1", "brand/psytify-mark-layer-2"];
    let data = DATA.get_or_init(|| {
        let paths = layer_paths(MARK_LAYERED);
        std::array::from_fn(|i| {
            let d = paths.get(i).copied().unwrap_or_default();
            layer_svg(d).into_bytes()
        })
    });
    std::array::from_fn(|i| Glyph::from_static(KEYS[i], data[i].as_slice()))
}

/// One layer as a mono SVG.
fn layer_svg(d: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 128 128\"><path fill=\"currentColor\" d=\"{d}\"/></svg>"
    )
}

/// The `d` of every `<path>` of `svg`, in order.
fn layer_paths(svg: &str) -> Vec<&str> {
    svg.split("<path ").skip(1).filter_map(|path| path.split(" d=\"").nth(1)?.split('"').next()).collect()
}

/// The word of the wordmark alone (the lockup without its mark: the letters in the light colour and the warm
/// tittle), cropped to the letters; width over height.
pub const WORD_RATIO: f32 = WORD_VIEW.2 / WORD_VIEW.3;
/// The crop of the lockup's view box that holds the letters: x, y, width, height.
const WORD_VIEW: (f32, f32, f32, f32) = (250.0, 56.0, 477.0, 138.0);

/// The word image (see [`WORD_RATIO`]).
///
/// `dark`: all in the window's near-black, for a ground in the accent (the opening animation, D-049).
pub fn word(dark: bool) -> Arc<Image> {
    static LIGHT: OnceLock<Arc<Image>> = OnceLock::new();
    static DARK: OnceLock<Arc<Image>> = OnceLock::new();
    let image = |svg: &str| {
        let width = (WORDMARK_H as f32 * WORD_RATIO).round() as u32;
        Arc::new(Image::from_bytes(ImageFormat::Svg, sized(svg, width, WORDMARK_H)))
    };
    if dark {
        DARK.get_or_init(|| image(&on_accent(&word_svg(WORDMARK)))).clone()
    } else {
        LIGHT.get_or_init(|| image(&word_svg(WORDMARK))).clone()
    }
}

/// `svg` with every fill in the window's background colour.
fn on_accent(svg: &str) -> String {
    use psytify_design::identity::palette::{ACCENT_WARM, BACKGROUND, TEXT_PRIMARY};
    let hex = |c: psytify_design::tokens::color::Rgba| format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
    svg.replace(&hex(TEXT_PRIMARY), &hex(BACKGROUND)).replace(&hex(ACCENT_WARM), &hex(BACKGROUND))
}

/// The lockup's SVG without its mark group and with the view box cropped to the letters.
fn word_svg(lockup: &str) -> String {
    let (x, y, w, h) = WORD_VIEW;
    let mut groups = lockup.split("<g ");
    let head = groups.next().unwrap_or_default();
    let letters: String = groups.skip(1).map(|g| format!("<g {g}")).collect();
    let head = match head.find("viewBox=\"") {
        Some(at) => {
            let end = head[at + 9..].find('"').map_or(head.len(), |n| at + 9 + n + 1);
            format!("{}viewBox=\"{x} {y} {w} {h}\"{}", &head[..at], &head[end..])
        }
        None => head.to_string(),
    };
    format!("{head}{letters}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_three_layers_are_the_paths_of_the_layered_mark_and_two_of_them_are_in_the_mono_mark() {
        let paths = super::layer_paths(super::MARK_LAYERED);
        assert_eq!(paths.len(), super::LAYERS);
        let mono = include_str!("../../../design/assets/brand/psytify-mark-mono.svg");
        let mono_d = super::layer_paths(mono);
        assert_eq!(mono_d.len(), 1);
        // The headphones and the eye are in the mono drawing as they are; its fringe is the layer cut where
        // the layers overlap, so the intro ends on the mono drawing, not on the stack.
        assert!(mono_d[0].contains(paths[0]) && mono_d[0].contains(paths[2]));
        let svg = super::layer_svg(paths[0]);
        assert!(svg.starts_with("<svg") && svg.contains("currentColor") && !svg.contains("Gradient"));
        assert_eq!(super::mark_layers().len(), super::LAYERS);
    }

    #[test]
    fn the_word_alone_is_the_lockup_without_its_mark() {
        let svg = super::word_svg(super::WORDMARK);
        assert_eq!(
            svg.matches("<path").count(),
            2,
            "the letters and the tittle, not the mark's three layers"
        );
        assert!(svg.contains("viewBox=\"250 56 477 138\""), "{}", &svg[..120.min(svg.len())]);
        assert!(svg.contains("FF8552"), "the warm tittle stays");
    }

    #[test]
    fn the_wordmark_gets_a_raster_size_once() {
        let svg = String::from_utf8(super::sized(super::WORDMARK, 10, 20)).unwrap_or_default();
        assert!(svg.starts_with("<svg width=\"10\" height=\"20\" xmlns"), "{}", &svg[..60.min(svg.len())]);
        assert_eq!(svg.matches("<svg ").count(), 1);
    }

    #[test]
    fn the_wordmark_ratio_follows_its_view_box() {
        let svg = super::WORDMARK;
        let view = svg.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).unwrap_or_default();
        let n: Vec<f32> = view.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        assert_eq!(n.len(), 4, "{view}");
        assert!((n[2] / n[3] - super::WORDMARK_RATIO).abs() < 1e-3, "{view}");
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

    #[test]
    fn the_word_on_the_accent_has_one_dark_colour() {
        let svg = super::on_accent(&super::word_svg(super::WORDMARK));
        assert!(svg.contains("#0B0B0C") && !svg.contains("#EAE9E6") && !svg.contains("#FF8552"));
    }

    #[test]
    fn the_dj_pictures_are_valid_pngs() {
        for bytes in [super::DJ_ICON, super::DJ_LISTENING, super::DJ_SPEAKING] {
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }
}
