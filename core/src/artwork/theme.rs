//! The colours and the blurred backdrop a screen takes from a cover, computed once per cover on a
//! blocking thread and kept in a small LRU ([`ThemeCache`]): the per-track Material scheme (seeded as
//! MaterialKolor seeds it from an image), the kmpalette swatches with the reference design's derived colours, and
//! a small pre-blurred copy of the cover that a frontend stretches behind a screen (never blurred per
//! frame).

use std::collections::VecDeque;
use std::sync::Arc;

use bytes::Bytes;
use psytify_design::m3::{self, Brightness, Scheme, Variant};
use psytify_design::tokens::color::Rgba;

use super::CoverPixels;
use super::palette::{self, Palette};

/// Side of the blurred backdrop, in pixels.
pub const BACKDROP_SIDE: u32 = 96;
/// Radius of each of the three box passes (together close to a Gaussian of sigma ~5.5 px, about 6 % of
/// the side, as the reference design's 24 dp haze over a ~400 dp artwork).
pub const BACKDROP_RADIUS: u32 = 5;
/// Themes kept: the tracks around the current one and the pages just visited.
pub const THEME_CACHE: usize = 24;

/// What a screen takes from a cover.
#[derive(Clone, Debug)]
pub struct ArtworkTheme {
    /// The cover's source colour (Celebi + Score), or the app seed when no colour suits.
    pub seed: Rgba,
    /// The TonalSpot schemes from [`ArtworkTheme::seed`], with the app's light-theme rules.
    pub dark: Scheme,
    pub light: Scheme,
    /// The Vibrant dark scheme (the reference design's M3 Expressive player).
    pub vibrant: Scheme,
    /// The kmpalette swatches.
    pub palette: Palette,
    /// The Spotify-style player gradient's top colour (`getColorFromPalette`), ending in
    /// `m3::color::PLAYER_BACKDROP`.
    pub player: Rgba,
    /// Immersive page background (album, playlist, artist headers).
    pub immersive: Rgba,
    /// The ambient glow's raw tint (the dominant swatch), `None` for a cover without one; the frontend
    /// shapes it with `m3::color::GLOW_*` ([`ArtworkTheme::glow_dark`], [`ArtworkTheme::glow_light`]).
    pub glow: Option<Rgba>,
    /// The cover blurred, [`BACKDROP_SIDE`] square RGBA.
    pub backdrop: CoverPixels,
}

impl ArtworkTheme {
    /// The glow in the dark theme: the tint's channels times `GLOW_DARK_FACTOR` (`rgbFactor(0.45)`).
    pub fn glow_dark(&self) -> Option<Rgba> {
        let factor = m3::color::GLOW_DARK_FACTOR;
        self.glow.map(|c| {
            let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| (f32::from(v) * factor).round().min(255.0) as u8);
            Rgba::rgb(r, g, b)
        })
    }

    /// The glow in the light theme: the tint mixed towards white (Oklab, as Compose `lerp`).
    pub fn glow_light(&self) -> Option<Rgba> {
        self.glow.map(|c| {
            let [r, g, b] = palette::towards_white([c.r(), c.g(), c.b()], m3::color::GLOW_LIGHT_TO_WHITE);
            Rgba::rgb(r, g, b)
        })
    }
}

/// The theme of a decoded cover. Pure and a few milliseconds long: run it off the UI thread.
pub fn theme_of(cover: &CoverPixels) -> ArtworkTheme {
    let sampled = palette::sample(&cover.rgba, cover.side, cover.side);
    let palette = Palette::of_sampled(&sampled);
    let opaque: Vec<u8> = sampled.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    let seed = m3::seed_from_pixels(&opaque).unwrap_or(m3::SEED);
    let rgb = |[r, g, b]: [u8; 3]| Rgba::rgb(r, g, b);
    ArtworkTheme {
        seed,
        dark: Scheme::from_seed(seed, Brightness::Dark, Variant::TonalSpot),
        light: Scheme::from_seed(seed, Brightness::Light, Variant::TonalSpot),
        vibrant: Scheme::from_seed(seed, Brightness::Dark, Variant::Vibrant),
        player: rgb(palette.player_color()),
        immersive: rgb(palette.immersive_background()),
        glow: palette.dominant.map(|s| rgb(s.rgb)),
        palette,
        backdrop: backdrop(cover),
    }
}

/// The cover reduced to [`BACKDROP_SIDE`] and blurred with three box passes per axis (edges clamped).
fn backdrop(cover: &CoverPixels) -> CoverPixels {
    let side = BACKDROP_SIDE.min(cover.side.max(1));
    let small = image::RgbaImage::from_raw(cover.side, cover.side, cover.rgba.to_vec())
        .map(|full| image::imageops::resize(&full, side, side, image::imageops::FilterType::Triangle))
        .map(image::RgbaImage::into_raw)
        .unwrap_or_else(|| vec![0; (side * side * 4) as usize]);
    let mut pixels = small;
    let mut scratch = vec![0u8; pixels.len()];
    for _ in 0..3 {
        box_pass(&pixels, &mut scratch, side as usize, BACKDROP_RADIUS as usize, true);
        box_pass(&scratch, &mut pixels, side as usize, BACKDROP_RADIUS as usize, false);
    }
    CoverPixels { side, rgba: Bytes::from(pixels), tint: cover.tint }
}

/// One horizontal (`rows`) or vertical box blur of radius `radius` over a `side` square, edges clamped.
fn box_pass(src: &[u8], dst: &mut [u8], side: usize, radius: usize, rows: bool) {
    if side == 0 {
        return;
    }
    let at = |line: usize, i: usize| if rows { (line * side + i) * 4 } else { (i * side + line) * 4 };
    let width = (2 * radius + 1) as u32;
    let last = side - 1;
    for line in 0..side {
        let mut sum = [0u32; 4];
        // The window around index 0, with the edge pixel repeated.
        for k in 0..=2 * radius {
            let i = k.saturating_sub(radius).min(last);
            let p = at(line, i);
            for c in 0..4 {
                sum[c] += u32::from(src[p + c]);
            }
        }
        for i in 0..side {
            let p = at(line, i);
            for c in 0..4 {
                dst[p + c] = u8::try_from((sum[c] + width / 2) / width).unwrap_or(u8::MAX);
            }
            let out = at(line, i.saturating_sub(radius));
            let inn = at(line, (i + radius + 1).min(last));
            for c in 0..4 {
                sum[c] = sum[c] + u32::from(src[inn + c]) - u32::from(src[out + c]);
            }
        }
    }
}

/// The last themes computed, by cover address: least recently used out beyond [`THEME_CACHE`].
#[derive(Debug, Default)]
pub(crate) struct ThemeCache {
    /// From the least to the most recently used.
    entries: VecDeque<(String, Arc<ArtworkTheme>)>,
}

impl ThemeCache {
    pub(crate) fn get(&mut self, url: &str) -> Option<Arc<ArtworkTheme>> {
        let at = self.entries.iter().position(|(known, _)| known == url)?;
        let entry = self.entries.remove(at)?;
        let theme = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(theme)
    }

    pub(crate) fn put(&mut self, url: String, theme: Arc<ArtworkTheme>) {
        self.entries.retain(|(known, _)| *known != url);
        self.entries.push_back((url, theme));
        while self.entries.len() > THEME_CACHE {
            self.entries.pop_front();
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(side: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> CoverPixels {
        let mut rgba = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                let [r, g, b] = pixel(x, y);
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        CoverPixels { side, rgba: Bytes::from(rgba), tint: [0, 0, 0] }
    }

    #[test]
    fn a_red_cover_gives_a_red_scheme_and_dark_backgrounds() {
        let theme = theme_of(&cover(256, |x, _| if x < 192 { [200, 30, 40] } else { [30, 30, 120] }));
        assert!(theme.seed.r() > theme.seed.b(), "{:?}", theme.seed);
        assert!(theme.dark.primary.r() > theme.dark.primary.b());
        assert_eq!(theme.glow, Some(Rgba::rgb(200, 24, 40)));
        // The immersive background is dark enough for white text.
        let l = psytify_design::contrast::relative_luminance(theme.immersive);
        assert!(l < 0.1, "{l}");
        assert_eq!(theme.light.background, Rgba::rgb(0xFA, 0xFA, 0xFA), "neutral light page");
        assert_eq!((theme.backdrop.side, theme.backdrop.rgba.len()), (96, 96 * 96 * 4));
    }

    #[test]
    fn a_grey_cover_keeps_the_app_seed() {
        let theme = theme_of(&cover(64, |_, _| [120, 120, 120]));
        assert_eq!(theme.seed, m3::SEED);
        assert_eq!(theme.dark, m3::DARK);
        assert_eq!(theme.backdrop.side, 64, "never enlarged");
    }

    #[test]
    fn the_backdrop_is_blurred() {
        // A hard edge in the middle becomes a ramp; flat areas stay flat.
        let theme = theme_of(&cover(96, |x, _| if x < 48 { [0, 0, 0] } else { [240, 240, 240] }));
        let row: Vec<u8> = (0..96).map(|x| theme.backdrop.rgba[x * 4]).collect();
        assert_eq!(row[0], 0);
        assert_eq!(row[95], 240);
        assert!(row[47] > 40 && row[47] < 200 && row[48] > 40 && row[48] < 200, "{row:?}");
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "monotonic ramp");
    }

    #[test]
    fn glow_follows_reference() {
        let theme = theme_of(&cover(32, |_, _| [200, 40, 100]));
        // The swatch is the 5-bit colour (200, 40, 96), times 0.45.
        assert_eq!(theme.glow_dark(), Some(Rgba::rgb(90, 18, 43)));
        let light = theme.glow_light().unwrap();
        assert!(light.r() > 230 && light.g() > 200, "{light:?}");
    }

    #[test]
    fn the_cache_is_bounded_and_least_recently_used() {
        let theme = Arc::new(theme_of(&cover(8, |_, _| [10, 200, 10])));
        let mut cache = ThemeCache::default();
        for i in 0..THEME_CACHE {
            cache.put(format!("u{i}"), Arc::clone(&theme));
        }
        assert!(cache.get("u0").is_some(), "u0 becomes the most recent");
        cache.put("new".into(), Arc::clone(&theme));
        assert_eq!(cache.len(), THEME_CACHE);
        assert!(cache.get("u1").is_none(), "u1 was the least recent");
        assert!(cache.get("u0").is_some());
        cache.put("u0".into(), theme);
        assert_eq!(cache.len(), THEME_CACHE, "replacing does not grow it");
    }
}
