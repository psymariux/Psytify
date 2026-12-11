//! Cover art for the `catalog` test data: abstract pictures drawn in code from a number, with no file, no
//! network and nothing copyrighted. The same number always gives the same picture.
//!
//! The covers of the test data have the address `fixture://cover/N`. [`CoreModel`](crate::core_model::CoreModel)
//! answers `artwork`, `artwork_side` and `artwork_theme` for those addresses with the pixels made here, so
//! the real cover pipeline (the deposit, the tiers, the tints, the blurred backdrop) runs on them untouched.

use std::sync::Arc;

use psytify_core::artwork::theme::{ArtworkTheme, theme_of};
use psytify_core::artwork::{COVER_SIDE_MAX, CoverPixels};
use tokio::sync::oneshot;

/// The address scheme of the test covers.
const PREFIX: &str = "fixture://cover/";

/// The address of the cover drawn from `seed`.
pub fn url(seed: u32) -> String {
    format!("{PREFIX}{seed}")
}

/// The address scheme of an image the person «picked» in the test data: the bytes stay in memory and are
/// decoded by the real core code, so the preview and the page show the file itself.
const OWN_PREFIX: &str = "fixture://own/";

static OWN: std::sync::Mutex<Vec<(String, Arc<Vec<u8>>)>> = std::sync::Mutex::new(Vec::new());

/// Keeps `bytes` as the picked image `n` of a playlist and gives its address.
pub fn keep_own(playlist: uuid::Uuid, version: u64, bytes: Vec<u8>) -> String {
    let url = format!("{OWN_PREFIX}{playlist}/{version}");
    if let Ok(mut own) = OWN.lock() {
        own.push((url.clone(), Arc::new(bytes)));
    }
    url
}

fn own_pixels(url: &str, side: u32) -> Option<CoverPixels> {
    // The core adds `?v=<version>` to a playlist image's address; the bytes are kept under the bare one.
    let url = url.split('?').next().unwrap_or(url);
    let bytes =
        OWN.lock().ok()?.iter().find(|(known, _)| known == url).map(|(_, bytes)| Arc::clone(bytes))?;
    psytify_core::artwork::decode_square_max(&bytes, side)
}

/// The seed an address carries, if it is one of ours.
fn seed_of(url: &str) -> Option<u32> {
    url.strip_prefix(PREFIX)?.parse().ok()
}

/// The address scheme of a test cover that is not square: a wide (3:2) or a tall (2:3) picture, as many real
/// covers and photos are. Its pixels go through the core's real decoder, which crops the central square.
const WIDE_PREFIX: &str = "fixture://wide/";
const TALL_PREFIX: &str = "fixture://tall/";

/// The address of the wide (3:2) picture drawn from `seed`.
pub fn wide_url(seed: u32) -> String {
    format!("{WIDE_PREFIX}{seed}")
}

/// The address of the tall (2:3) picture drawn from `seed`.
pub fn tall_url(seed: u32) -> String {
    format!("{TALL_PREFIX}{seed}")
}

/// The seed and the shape (width, height in pixels) of a non-square address.
fn framed_of(url: &str) -> Option<(u32, u32, u32)> {
    if let Some(seed) = url.strip_prefix(WIDE_PREFIX) {
        return Some((seed.parse().ok()?, 600, 400));
    }
    let seed = url.strip_prefix(TALL_PREFIX)?;
    Some((seed.parse().ok()?, 400, 600))
}

/// A non-square picture encoded as a PNG file, then decoded as the core decodes a downloaded cover.
fn framed_pixels(url: &str, side: u32) -> Option<CoverPixels> {
    let (seed, width, height) = framed_of(url)?;
    let image = image::RgbaImage::from_raw(width, height, draw(seed, width, height))?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    psytify_core::artwork::decode_square_max(bytes.get_ref(), side)
}

/// The pixels of any of our addresses, at most `side` wide.
fn any_pixels(url: &str, side: u32) -> Option<CoverPixels> {
    seed_of(url)
        .map(|seed| cover(seed, side))
        .or_else(|| framed_pixels(url, side))
        .or_else(|| own_pixels(url, side))
}

/// The pixels for `url`, at most `side` wide, ready as a core's answer. `None` (a drawn placeholder) if the
/// address is not one of ours.
pub fn pixels_answer(url: &str, side: u32) -> oneshot::Receiver<Option<CoverPixels>> {
    let (done, answer) = oneshot::channel();
    let _ = done.send(any_pixels(url, side));
    answer
}

/// The theme of the cover at `url` (colours of the page, glow, blurred backdrop), computed on a small
/// picture: the backdrop is blurred anyway.
pub fn theme_answer(url: &str) -> oneshot::Receiver<Option<Arc<ArtworkTheme>>> {
    let (done, answer) = oneshot::channel();
    let pixels = any_pixels(url, THEME_SIDE);
    let _ = done.send(pixels.map(|pixels| Arc::new(theme_of(&pixels))));
    answer
}

/// Side of the picture the theme is taken from.
const THEME_SIDE: u32 = 128;

type Rgb = [f32; 3];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A colour from hue (degrees), saturation and lightness (both 0 to 1).
fn hsl(hue: f32, s: f32, l: f32) -> Rgb {
    let hue = hue.rem_euclid(360.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match hue as u32 / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// The colours of a cover: a deep ground, a mid tone and a light accent, whose hue follows the seed.
struct Palette {
    ground: Rgb,
    mid: Rgb,
    accent: Rgb,
}

impl Palette {
    fn of(seed: u32) -> Self {
        // The golden-ratio step spreads neighbouring seeds over the whole wheel.
        // Seeds 8 apart land on nearly the same hue, so each block of 8 is turned by 40 degrees.
        let hue = (seed as f32 * 137.508 + (seed / 8) as f32 * 40.0 + 20.0) % 360.0;
        Self {
            ground: hsl(hue, 0.38, 0.16),
            mid: hsl(hue + 28.0, 0.42, 0.40),
            accent: hsl(hue + 168.0, 0.62, 0.74),
        }
    }
}

/// A small integer hash for the paper grain.
fn grain(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFF) as f32 / 255.0 - 0.5
}

/// The picture for `seed` as a square of `side` pixels (at most [`COVER_SIDE_MAX`]), opaque RGBA.
pub fn cover(seed: u32, side: u32) -> CoverPixels {
    let side = side.clamp(8, COVER_SIDE_MAX);
    let rgba = draw(seed, side, side);
    let mut sum = [0u64; 3];
    for pixel in rgba.as_chunks::<4>().0 {
        for (total, channel) in sum.iter_mut().zip(pixel) {
            *total += u64::from(*channel);
        }
    }
    let count = u64::from(side) * u64::from(side);
    let tint = sum.map(|total| u8::try_from(total / count).unwrap_or(u8::MAX));
    CoverPixels { side, rgba: rgba.into(), tint }
}

/// The picture for `seed` over `width` x `height` pixels, opaque RGBA (stretched when it is not square).
fn draw(seed: u32, width: u32, height: u32) -> Vec<u8> {
    let palette = Palette::of(seed);
    // Neighbouring seeds change motif, and every fourth seed shifts the cycle.
    let motif = (seed + seed / 4) % 4;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let v = (y as f32 + 0.5) / height as f32;
            let aa = 1.5 / width.min(height) as f32;
            let base = match motif {
                0 => sun_over_sea(&palette, seed, u, v, aa),
                1 => waves(&palette, u, v, aa),
                2 => moon_and_lattice(&palette, seed, u, v, aa),
                _ => bands(&palette, seed, u, v, aa),
            };
            let noise = grain(x, y, seed) * 0.035;
            let pixel = base.map(|c| ((c + noise).clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
    }
    rgba
}

/// A low sun over a sea of horizontal strokes.
fn sun_over_sea(p: &Palette, seed: u32, u: f32, v: f32, aa: f32) -> Rgb {
    let horizon = 0.64;
    let sky = mix(p.ground, p.mid, smooth(0.0, horizon, v));
    let radius = 0.20 + 0.03 * (seed % 3) as f32;
    let distance = ((u - 0.5).powi(2) + (v - 0.44).powi(2)).sqrt();
    let sun = (1.0 - smooth(radius - aa, radius + aa, distance)) * (1.0 - smooth(horizon - aa, horizon, v));
    let sky = mix(sky, p.accent, sun);
    let depth = ((v - horizon) / (1.0 - horizon)).clamp(0.0, 1.0);
    let sea = mix(p.mid, p.ground, depth);
    let stroke = smooth(0.35, 0.5, ((v * 26.0 * (1.0 + depth)).fract() - 0.5).abs());
    let glint = (1.0 - smooth(0.0, 0.12 + 0.2 * depth, (u - 0.5).abs())) * 0.55;
    let sea = mix(sea, p.accent, glint * (1.0 - stroke));
    mix(sky, sea, smooth(horizon - aa, horizon + aa, v))
}

/// Overlapping rings in staggered rows (a wave pattern), the lower rows drawn over the upper ones.
fn waves(p: &Palette, u: f32, v: f32, aa: f32) -> Rgb {
    let cell = 0.25;
    let mut colour = mix(p.ground, p.mid, v);
    let row0 = ((v / (cell / 2.0)) as i32 - 2).max(0);
    for row in row0..row0 + 5 {
        let cy = row as f32 * cell / 2.0;
        let shift = if row % 2 == 0 { 0.0 } else { cell / 2.0 };
        let col0 = ((u - shift) / cell) as i32 - 1;
        for col in col0..col0 + 3 {
            let cx = shift + col as f32 * cell;
            let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
            let r = cell * 0.62;
            if d < r {
                let t = d / r;
                let ring = smooth(0.0, 0.2, ((t * 3.0).fract() - 0.5).abs() - 0.18);
                let fill = mix(p.mid, p.accent, t * 0.6);
                colour = mix(p.ground, fill, 0.35 + 0.65 * (1.0 - ring));
                colour = mix(colour, p.accent, smooth(r - 6.0 * aa, r, d) * 0.5);
            }
        }
    }
    colour
}

/// A crescent moon over a lattice of thin vertical lines.
fn moon_and_lattice(p: &Palette, seed: u32, u: f32, v: f32, aa: f32) -> Rgb {
    let ground = mix(p.ground, p.mid, smooth(0.0, 1.2, v) * 0.5);
    let shift = 0.04 + 0.02 * (seed % 5) as f32;
    let outer = ((u - 0.5).powi(2) + (v - 0.40).powi(2)).sqrt();
    let inner = ((u - 0.5 - shift).powi(2) + (v - 0.40 + 0.03).powi(2)).sqrt();
    let disc = 1.0 - smooth(0.24 - aa, 0.24 + aa, outer);
    let bite = 1.0 - smooth(0.21 - aa, 0.21 + aa, inner);
    let moon = (disc * (1.0 - bite)).clamp(0.0, 1.0);
    let lattice = if v > 0.7 {
        let bar = smooth(0.46, 0.5, ((u * 16.0).fract() - 0.5).abs());
        (1.0 - bar) * 0.5 * smooth(0.7, 0.76, v)
    } else {
        0.0
    };
    let with_moon = mix(ground, p.accent, moon);
    mix(with_moon, p.mid, lattice)
}

/// Three diagonal bands and a small round seal.
fn bands(p: &Palette, seed: u32, u: f32, v: f32, aa: f32) -> Rgb {
    let slope = 0.35 + 0.1 * (seed % 4) as f32;
    let t = u + v * slope;
    let colour = if t < 0.55 {
        p.ground
    } else if t < 1.0 {
        mix(p.ground, p.mid, 0.9)
    } else {
        p.mid
    };
    let edge = smooth(-aa, aa, (t - 0.55).abs().min((t - 1.0).abs()) - 0.004);
    let colour = mix(p.accent, colour, edge.max(0.0));
    let seal = ((u - 0.72).powi(2) + (v - 0.30).powi(2)).sqrt();
    mix(colour, p.accent, 1.0 - smooth(0.11 - aa, 0.11 + aa, seal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_draws_the_same_picture_and_different_seeds_differ() {
        let a = cover(3, 64);
        assert_eq!(a.rgba, cover(3, 64).rgba);
        assert_ne!(a.rgba, cover(4, 64).rgba);
        assert_eq!(a.rgba.len(), 64 * 64 * 4);
        assert!(a.rgba.chunks(4).all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn all_four_motifs_are_drawn_and_none_is_flat() {
        for seed in 0..4 {
            let picture = cover(seed, 48);
            let first = &picture.rgba[..3];
            assert!(picture.rgba.chunks(4).any(|pixel| pixel[..3] != *first), "seed {seed} is flat");
        }
    }

    #[test]
    fn only_our_addresses_are_answered() {
        assert_eq!(seed_of(&url(7)), Some(7));
        assert_eq!(seed_of("https://example.com/a.jpg"), None);
        assert_eq!(seed_of("fixture://cover/x"), None);
        assert!(cover(1, 10_000).side <= COVER_SIDE_MAX);
    }

    #[test]
    fn wide_and_tall_pictures_come_back_square_through_the_core_decoder() {
        for url in [wide_url(5), tall_url(9)] {
            let pixels = any_pixels(&url, 128).expect("a decoded picture");
            assert_eq!(pixels.side, 128);
            assert_eq!(pixels.rgba.len(), 128 * 128 * 4);
        }
        assert!(framed_of("fixture://wide/x").is_none() && framed_of(&url(3)).is_none());
    }
}
