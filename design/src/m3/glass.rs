//! «Liquid Glass», the desktop's translucent style: the panels and the floating surfaces are glass over the
//! playing cover, blurred and darkened under the whole window. GPUI has no live backdrop blur, so the glass
//! is made of what is cheap to draw: the core's pre-blurred 96 px backdrop toned here once per cover, a
//! translucent fill, a light rim and a specular top edge.
//!
//! Text stays readable by construction: [`tone`] caps the backdrop's luminance at [`BACKDROP_MAX_LUMINANCE`],
//! and the fills over it are light enough that body text keeps 4.5:1 on the brightest glass (tests below).

use super::scheme::{DARK, Scheme};
use crate::tokens::color::Rgba;

/// The backdrop's luminance cap (relative luminance, 0..1): above it a pixel is scaled down, hue kept.
pub const BACKDROP_MAX_LUMINANCE: f32 = 0.028;
/// The saturation boost before the cap (1 = as it is): the glass's vibrancy.
pub const BACKDROP_SATURATION: f32 = 1.45;
/// Side of the toned backdrop texture: the core's 96 px backdrop upscaled, so the window and the surfaces
/// cropped from it meet within a few pixels.
pub const BACKDROP_SIDE: u32 = 192;

/// The window under the backdrop (and the whole window before a cover arrives).
pub const WINDOW: Rgba = Rgba::rgb(0x0A, 0x0E, 0x13);

/// The page panel: barely frosted, the backdrop shows through.
pub const PAGE_FILL: Rgba = Rgba([0xFF, 0xFF, 0xFF, 0x08]);
/// Sidebar and side panel: regular glass.
pub const PANEL_FILL: Rgba = Rgba([0xFF, 0xFF, 0xFF, 0x14]);
/// Floating surfaces over the content (capsule player, menus, dialogs, notices): a darker tint over the
/// cropped backdrop, then a light frost, so the content under them never shows through.
pub const FLOAT_SHADE: Rgba = Rgba([0x00, 0x00, 0x00, 0x38]);
pub const FLOAT_FILL: Rgba = Rgba([0xFF, 0xFF, 0xFF, 0x1A]);
/// The rim all around a pane.
pub const RIM: Rgba = Rgba([0xFF, 0xFF, 0xFF, 0x2B]);
/// The specular top edge (light from above), over the rim.
pub const SPECULAR: Rgba = Rgba([0xFF, 0xFF, 0xFF, 0x80]);
/// The soft shadow under floating surfaces.
pub const SHADOW: Rgba = Rgba([0x00, 0x00, 0x00, 0x66]);
pub const SHADOW_BLUR: f32 = 24.0;
pub const SHADOW_Y: f32 = 8.0;

/// Radii (dp): softer and larger than Material's.
pub const RADIUS_PANEL: f32 = 22.0;
pub const RADIUS_MENU: f32 = 20.0;
pub const RADIUS_CARD: f32 = 14.0;
pub const RADIUS_ARTWORK: f32 = 8.0;
pub const RADIUS_DIALOG: f32 = 32.0;

/// The scheme of the glass: Material's dark roles with translucent white containers and outlines, so cards,
/// chips, rows and buttons are frosted over whatever glass they sit on.
pub const SCHEME: Scheme = scheme_over(DARK);

/// The glass roles over the colour roles of `base` (the dark scheme of another seed).
pub const fn scheme_over(base: Scheme) -> Scheme {
    Scheme {
        surface_container_lowest: Rgba([0xFF, 0xFF, 0xFF, 0x05]),
        surface_container_low: Rgba([0xFF, 0xFF, 0xFF, 0x08]),
        surface_container: Rgba([0xFF, 0xFF, 0xFF, 0x0D]),
        surface_container_high: Rgba([0xFF, 0xFF, 0xFF, 0x14]),
        surface_container_highest: Rgba([0xFF, 0xFF, 0xFF, 0x1A]),
        surface_variant: Rgba([0xFF, 0xFF, 0xFF, 0x17]),
        outline_variant: Rgba([0xFF, 0xFF, 0xFF, 0x2E]),
        on_surface: Rgba::rgb(0xF4, 0xF6, 0xF8),
        on_background: Rgba::rgb(0xF4, 0xF6, 0xF8),
        on_surface_variant: Rgba::rgb(0xC8, 0xD0, 0xD5),
        ..base
    }
}

fn linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encode(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// One backdrop pixel toned for the glass: saturation times [`BACKDROP_SATURATION`] (in linear light,
/// around its luminance), then the luminance capped at [`BACKDROP_MAX_LUMINANCE`] with the hue kept.
pub fn tone([r, g, b]: [u8; 3]) -> [u8; 3] {
    let lin = [linear(r), linear(g), linear(b)];
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let y = luma(lin);
    let vivid = lin.map(|c| (y + (c - y) * BACKDROP_SATURATION).max(0.0));
    let y2 = luma(vivid);
    let scale = if y2 > BACKDROP_MAX_LUMINANCE { BACKDROP_MAX_LUMINANCE / y2 } else { 1.0 };
    vivid.map(|c| encode(c * scale))
}

/// The core's square RGBA backdrop (`side` px) toned and upscaled (bilinear) to [`BACKDROP_SIDE`], opaque.
/// Done once per cover, off the UI thread. An input of the wrong length gives the fallback.
pub fn backdrop(side: u32, rgba: &[u8]) -> Vec<u8> {
    let side_us = side as usize;
    if side == 0 || rgba.len() != side_us * side_us * 4 {
        return fallback();
    }
    // Tone first (on the small image), then upscale.
    let toned: Vec<[u8; 3]> = rgba.as_chunks::<4>().0.iter().map(|p| tone([p[0], p[1], p[2]])).collect();
    upscale(side_us, &toned)
}

/// [`backdrop`] with the cover's light and dark kept but its hue replaced by `tint` (a fixed accent colour):
/// each pixel becomes `tint` at the pixel's brightness, then toned like any backdrop.
pub fn backdrop_tinted(side: u32, rgba: &[u8], tint: Rgba) -> Vec<u8> {
    let side_us = side as usize;
    if side == 0 || rgba.len() != side_us * side_us * 4 {
        return fallback();
    }
    let toned: Vec<[u8; 3]> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let y = (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.0;
            let k = (0.35 + 1.3 * y).min(1.0);
            tone([tint.r(), tint.g(), tint.b()].map(|c| (f32::from(c) * k).round() as u8))
        })
        .collect();
    upscale(side_us, &toned)
}

/// Bilinear upscale of a square RGB image to [`BACKDROP_SIDE`] RGBA, sampling at texel centres as a GPU does.
fn upscale(side: usize, rgb: &[[u8; 3]]) -> Vec<u8> {
    let out = BACKDROP_SIDE as usize;
    let mut pixels = Vec::with_capacity(out * out * 4);
    let ratio = side as f32 / out as f32;
    let at = |x: usize, y: usize| rgb[y.min(side - 1) * side + x.min(side - 1)];
    for oy in 0..out {
        let fy = ((oy as f32 + 0.5) * ratio - 0.5).max(0.0);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        for ox in 0..out {
            let fx = ((ox as f32 + 0.5) * ratio - 0.5).max(0.0);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
            for i in 0..3 {
                let top = f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * tx;
                let bottom = f32::from(c[i]) + (f32::from(d[i]) - f32::from(c[i])) * tx;
                pixels.push((top + (bottom - top) * ty).round() as u8);
            }
            pixels.push(255);
        }
    }
    pixels
}

/// The backdrop before any cover: the window colour with two soft glows of the app's seed colours (primary
/// at the top left, tertiary at the bottom right), toned like a cover. RGBA, [`BACKDROP_SIDE`] square.
pub fn fallback() -> Vec<u8> {
    const SIDE: usize = 48;
    let glow = |c: Rgba, x: f32, y: f32, cx: f32, cy: f32, r: f32| {
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / r;
        let w = (1.0 - d).clamp(0.0, 1.0);
        let w = w * w * (3.0 - 2.0 * w);
        [f32::from(c.r()) * w, f32::from(c.g()) * w, f32::from(c.b()) * w]
    };
    let mut rgb = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (fx, fy) = (x as f32 / SIDE as f32, y as f32 / SIDE as f32);
            let a = glow(DARK.primary_container, fx, fy, 0.15, 0.1, 0.85);
            let b = glow(DARK.tertiary_container, fx, fy, 0.95, 0.9, 0.8);
            let base = [WINDOW.r(), WINDOW.g(), WINDOW.b()].map(f32::from);
            let px: [u8; 3] = std::array::from_fn(|i| (base[i] + a[i] + b[i]).round().min(255.0) as u8);
            rgb.push(tone(px));
        }
    }
    upscale(SIDE, &rgb)
}

/// `top` over `bottom` with `top`'s alpha, blended in sRGB as the desktop renderer does; opaque result.
pub fn over(top: Rgba, bottom: Rgba) -> Rgba {
    let a = f32::from(top.a()) / 255.0;
    let mix = |t: u8, b: u8| (f32::from(b) + (f32::from(t) - f32::from(b)) * a).round() as u8;
    Rgba::rgb(mix(top.r(), bottom.r()), mix(top.g(), bottom.g()), mix(top.b(), bottom.b()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::{AA_TEXT, contrast_ratio, relative_luminance};

    /// Saturated and grey extremes: every one comes out at the cap at most.
    const EXTREMES: [[u8; 3]; 9] = [
        [255, 255, 255],
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 255, 0],
        [0, 255, 255],
        [255, 0, 255],
        [255, 200, 120],
        [128, 128, 128],
    ];

    #[test]
    fn the_toned_backdrop_never_passes_the_cap() {
        for px in EXTREMES {
            let [r, g, b] = tone(px);
            let y = relative_luminance(Rgba::rgb(r, g, b));
            assert!(y <= f64::from(BACKDROP_MAX_LUMINANCE) + 0.004, "{px:?} -> {y:.4}");
        }
        // Dark pixels keep their luminance (only the saturation grows).
        let dark = tone([20, 30, 40]);
        assert!(dark.iter().all(|c| *c < 60));
    }

    #[test]
    fn body_text_keeps_aa_contrast_on_the_brightest_glass() {
        for px in EXTREMES {
            let [r, g, b] = tone(px);
            let backdrop = Rgba::rgb(r, g, b);
            let page = over(PAGE_FILL, backdrop);
            let panel = over(PANEL_FILL, backdrop);
            let float = over(FLOAT_FILL, over(FLOAT_SHADE, backdrop));
            // A card or a selected row on the panel: the brightest container over the panel glass.
            let card = over(SCHEME.surface_container_highest, panel);
            for bg in [backdrop, page, panel, float, card] {
                for fg in [SCHEME.on_surface, SCHEME.on_surface_variant, SCHEME.primary] {
                    let ratio = contrast_ratio(fg, bg);
                    assert!(ratio >= AA_TEXT, "{fg:?} on {bg:?} (from {px:?}): {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn a_tinted_backdrop_keeps_the_cover_light_and_the_accent_hue() {
        let side = 2u32;
        let mut rgba = Vec::new();
        for y in [0u8, 255] {
            rgba.extend_from_slice(&[y, y, y, 255]);
            rgba.extend_from_slice(&[y, y, y, 255]);
        }
        let tint = Rgba::rgb(0x9A, 0x7B, 0xEA);
        let out = backdrop_tinted(side, &rgba, tint);
        let px = |i: usize| &out[i * 4..i * 4 + 3];
        let (dark, light) = (px(0), px((BACKDROP_SIDE * (BACKDROP_SIDE - 1)) as usize));
        assert!(light.iter().sum::<u8>() > dark.iter().sum::<u8>(), "the light follows the cover");
        assert!(light[2] > light[1], "violet stays blue-leaning: {light:?}");
    }

    #[test]
    fn the_backdrop_is_upscaled_opaque_and_the_fallback_has_colour() {
        let side = 4u32;
        let rgba: Vec<u8> = (0..side * side).flat_map(|i| [(i * 16) as u8, 80, 200, 255]).collect();
        let out = backdrop(side, &rgba);
        assert_eq!(out.len(), (BACKDROP_SIDE * BACKDROP_SIDE * 4) as usize);
        assert!(out.chunks(4).all(|p| p[3] == 255));
        assert_eq!(backdrop(3, &rgba).len(), out.len(), "a wrong length falls back");
        let fallback = fallback();
        let corner = &fallback[..3];
        let centre = (BACKDROP_SIDE as usize / 2 * BACKDROP_SIDE as usize + BACKDROP_SIDE as usize / 2) * 4;
        assert_ne!(corner, &fallback[centre..centre + 3], "two glows, not a flat colour");
    }

    #[test]
    fn over_blends_like_the_renderer() {
        assert_eq!(over(Rgba([255, 255, 255, 0]), Rgba::rgb(10, 20, 30)), Rgba::rgb(10, 20, 30));
        assert_eq!(over(Rgba([255, 255, 255, 255]), Rgba::rgb(10, 20, 30)), Rgba::rgb(255, 255, 255));
        assert_eq!(over(Rgba([0, 0, 0, 128]), Rgba::rgb(200, 200, 200)), Rgba::rgb(100, 100, 100));
    }
}
