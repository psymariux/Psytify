//! The artwork palette as the reference design reads it: a port of AndroidX Palette, which kmpalette 3.1 (the
//! library the reference design uses) carries over unchanged: median-cut quantization of 5-bit RGB to at most 16
//! colours, the default filter (no near black, near white or the red «I line» of skin tones), the
//! dominant swatch and the six targets (vibrant and muted, each light, normal and dark) scored on
//! saturation, lightness and population. Plus the two colours the reference design derives from it
//! (`composeApp/.../extension/UIExt.kt`: `getColorFromPalette`, `toImmersiveBackground`).
//!
//! Pure functions on RGBA bytes: the core runs them on a blocking thread, once per cover.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Palette's default resize area (`DEFAULT_RESIZE_BITMAP_AREA`): the image is scored at 112 x 112.
pub const SAMPLE_SIDE: u32 = 112;
/// Palette's default number of colours (`DEFAULT_CALCULATE_NUMBER_COLORS`).
const MAX_COLORS: usize = 16;
const WORD: u32 = 5;
const WORD_MASK: u32 = (1 << WORD) - 1;

/// A colour of the image and how many sampled pixels it stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub rgb: [u8; 3],
    pub population: u32,
}

impl Swatch {
    fn hsl(&self) -> [f32; 3] {
        hsl(self.rgb)
    }
}

/// The swatches of an image. Each target can be missing (a grey cover has no vibrant colour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    /// The swatch with the most pixels.
    pub dominant: Option<Swatch>,
    pub light_vibrant: Option<Swatch>,
    pub vibrant: Option<Swatch>,
    pub dark_vibrant: Option<Swatch>,
    pub light_muted: Option<Swatch>,
    pub muted: Option<Swatch>,
    pub dark_muted: Option<Swatch>,
}

/// A Palette target: ranges and ideal values of saturation and lightness (`Target.java`).
struct Target {
    saturation: [f32; 3],
    lightness: [f32; 3],
}

impl Target {
    const fn new(saturation: [f32; 3], lightness: [f32; 3]) -> Self {
        Self { saturation, lightness }
    }
}

const VIBRANT_S: [f32; 3] = [0.35, 1.0, 1.0];
const MUTED_S: [f32; 3] = [0.0, 0.3, 0.4];
const LIGHT_L: [f32; 3] = [0.55, 0.74, 1.0];
const NORMAL_L: [f32; 3] = [0.3, 0.5, 0.7];
const DARK_L: [f32; 3] = [0.0, 0.26, 0.45];
/// Default weights, already normalised (they sum to 1).
const WEIGHT_SATURATION: f32 = 0.24;
const WEIGHT_LIGHTNESS: f32 = 0.52;
const WEIGHT_POPULATION: f32 = 0.24;

impl Palette {
    /// The palette of `width` x `height` RGBA pixels, scaled down to the [`SAMPLE_SIDE`] area first
    /// (nearest neighbour, as Palette does). Alpha is ignored.
    pub fn of_rgba(rgba: &[u8], width: u32, height: u32) -> Self {
        let pixels = sample(rgba, width, height);
        Self::of_sampled(&pixels)
    }

    /// The palette of pixels already sampled.
    pub(crate) fn of_sampled(pixels: &[[u8; 3]]) -> Self {
        let swatches = quantize(pixels, MAX_COLORS);
        // The first of the largest, as `findDominantSwatch`.
        let dominant = swatches.iter().copied().fold(None, |best: Option<Swatch>, swatch| {
            if best.is_none_or(|top| swatch.population > top.population) { Some(swatch) } else { best }
        });
        let max_population = dominant.map_or(1, |s| s.population.max(1)) as f32;
        // Order of `Palette.Builder`: each target takes the best swatch the earlier ones left.
        let targets = [
            Target::new(VIBRANT_S, LIGHT_L),
            Target::new(VIBRANT_S, NORMAL_L),
            Target::new(VIBRANT_S, DARK_L),
            Target::new(MUTED_S, LIGHT_L),
            Target::new(MUTED_S, NORMAL_L),
            Target::new(MUTED_S, DARK_L),
        ];
        let mut used: Vec<[u8; 3]> = Vec::new();
        let mut chosen = [None; 6];
        for (slot, target) in chosen.iter_mut().zip(&targets) {
            let mut best: Option<(Swatch, f32)> = None;
            for swatch in &swatches {
                let [_, s, l] = swatch.hsl();
                let fits = s >= target.saturation[0]
                    && s <= target.saturation[2]
                    && l >= target.lightness[0]
                    && l <= target.lightness[2]
                    && !used.contains(&swatch.rgb);
                if !fits {
                    continue;
                }
                let score = WEIGHT_SATURATION * (1.0 - (s - target.saturation[1]).abs())
                    + WEIGHT_LIGHTNESS * (1.0 - (l - target.lightness[1]).abs())
                    + WEIGHT_POPULATION * (swatch.population as f32 / max_population);
                if best.is_none_or(|(_, top)| score > top) {
                    best = Some((*swatch, score));
                }
            }
            *slot = best.map(|(swatch, _)| swatch);
            if let Some(swatch) = *slot {
                used.push(swatch.rgb);
            }
        }
        let [light_vibrant, vibrant, dark_vibrant, light_muted, muted, dark_muted] = chosen;
        Self { dominant, light_vibrant, vibrant, dark_vibrant, light_muted, muted, dark_muted }
    }

    /// The Spotify-style player's gradient colour (`getColorFromPalette`): dark vibrant, then dark
    /// muted, vibrant, muted, light vibrant, light muted; black without any.
    pub fn player_color(&self) -> [u8; 3] {
        [self.dark_vibrant, self.dark_muted, self.vibrant, self.muted, self.light_vibrant, self.light_muted]
            .into_iter()
            .flatten()
            .map(|s| s.rgb)
            .next()
            .unwrap_or([0, 0, 0])
    }

    /// The immersive page background (`toImmersiveBackground`): dominant, else muted, else vibrant,
    /// pulled towards black by `0.35 + 0.45 * luma` (lighter artwork darkens more) in Oklab, as Compose's
    /// `lerp` does. Black without any.
    pub fn immersive_background(&self) -> [u8; 3] {
        let Some(base) = [self.dominant, self.muted, self.vibrant].into_iter().flatten().next() else {
            return [0, 0, 0];
        };
        let [r, g, b] = base.rgb.map(|c| f32::from(c) / 255.0);
        let luminance = 0.299 * r + 0.587 * g + 0.114 * b;
        towards_black(base.rgb, 0.35 + 0.45 * luminance)
    }
}

/// Nearest-neighbour scale to the [`SAMPLE_SIDE`] area (`Palette.Builder.scaleBitmapDown` with
/// `createScaledBitmap(..., filter = false)`), as RGB.
pub(crate) fn sample(rgba: &[u8], width: u32, height: u32) -> Vec<[u8; 3]> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Vec::new();
    }
    let area = (w * h) as f64;
    let target = f64::from(SAMPLE_SIDE * SAMPLE_SIDE);
    let (sw, sh) = if area > target {
        let ratio = (target / area).sqrt();
        (((w as f64) * ratio).ceil() as usize, ((h as f64) * ratio).ceil() as usize)
    } else {
        (w, h)
    };
    let mut out = Vec::with_capacity(sw * sh);
    for y in 0..sh {
        let sy = (y * h / sh).min(h - 1);
        for x in 0..sw {
            let sx = (x * w / sw).min(w - 1);
            let i = (sy * w + sx) * 4;
            out.push([rgba[i], rgba[i + 1], rgba[i + 2]]);
        }
    }
    out
}

/// HSL as `ColorUtils.RGBToHSL`: hue in degrees, saturation and lightness in 0..=1.
pub(crate) fn hsl(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) / 2.0;
    let (mut h, s) = if max == min {
        (0.0, 0.0)
    } else {
        let h = if max == r {
            ((g - b) / delta) % 6.0
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (h, delta / (1.0 - (2.0 * l - 1.0).abs()))
    };
    h = (h * 60.0) % 360.0;
    if h < 0.0 {
        h += 360.0;
    }
    [h.clamp(0.0, 360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)]
}

/// Palette's `DEFAULT_FILTER`: no near black, near white, nor the red «I line».
fn allowed(rgb: [u8; 3]) -> bool {
    let [h, s, l] = hsl(rgb);
    let near_red_i_line = (10.0..=37.0).contains(&h) && s <= 0.82;
    l > 0.05 && l < 0.95 && !near_red_i_line
}

fn red5(c: u32) -> u32 {
    (c >> (2 * WORD)) & WORD_MASK
}
fn green5(c: u32) -> u32 {
    (c >> WORD) & WORD_MASK
}
fn blue5(c: u32) -> u32 {
    c & WORD_MASK
}

fn to_888(r: u32, g: u32, b: u32) -> [u8; 3] {
    [r, g, b].map(|c| u8::try_from(c << (8 - WORD)).unwrap_or(u8::MAX))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Red,
    Green,
    Blue,
}

/// A box of the colour cube over `colors[lower..=upper]` (`ColorCutQuantizer.Vbox`).
#[derive(Clone, Copy)]
struct Vbox {
    lower: usize,
    upper: usize,
    population: u64,
    min: [u32; 3],
    max: [u32; 3],
    /// Insertion order: equal volumes leave the queue in a fixed order.
    order: u32,
}

impl Vbox {
    fn new(lower: usize, upper: usize, colors: &[u32], histogram: &[u32], order: u32) -> Self {
        let mut vbox = Self { lower, upper, population: 0, min: [u32::MAX; 3], max: [0; 3], order };
        vbox.fit(colors, histogram);
        vbox
    }

    fn fit(&mut self, colors: &[u32], histogram: &[u32]) {
        self.min = [u32::MAX; 3];
        self.max = [0; 3];
        self.population = 0;
        for &color in &colors[self.lower..=self.upper] {
            let channels = [red5(color), green5(color), blue5(color)];
            for ((min, max), channel) in self.min.iter_mut().zip(self.max.iter_mut()).zip(channels) {
                *min = (*min).min(channel);
                *max = (*max).max(channel);
            }
            self.population += u64::from(histogram[color as usize]);
        }
    }

    fn volume(&self) -> u32 {
        (0..3).map(|i| self.max[i] - self.min[i] + 1).product()
    }

    fn can_split(&self) -> bool {
        self.upper > self.lower
    }

    fn longest(&self) -> Dimension {
        let len = |i: usize| self.max[i] - self.min[i];
        let (r, g, b) = (len(0), len(1), len(2));
        if r >= g && r >= b {
            Dimension::Red
        } else if g >= r && g >= b {
            Dimension::Green
        } else {
            Dimension::Blue
        }
    }

    /// Sorts the box's colours along its longest side and returns the index where half its pixels are.
    fn split_point(&self, colors: &mut [u32], histogram: &[u32]) -> usize {
        let dimension = self.longest();
        let slice = &mut colors[self.lower..=self.upper];
        let key = |c: u32| match dimension {
            Dimension::Red => c,
            Dimension::Green => (green5(c) << (2 * WORD)) | (red5(c) << WORD) | blue5(c),
            Dimension::Blue => (blue5(c) << (2 * WORD)) | (green5(c) << WORD) | red5(c),
        };
        slice.sort_unstable_by_key(|c| key(*c));
        let mid = self.population / 2;
        let mut count = 0u64;
        for i in self.lower..=self.upper {
            count += u64::from(histogram[colors[i] as usize]);
            if count >= mid {
                return i.min(self.upper - 1);
            }
        }
        self.lower
    }

    fn average(&self, colors: &[u32], histogram: &[u32]) -> Swatch {
        let (mut r, mut g, mut b, mut total) = (0u64, 0u64, 0u64, 0u64);
        for &color in &colors[self.lower..=self.upper] {
            let n = u64::from(histogram[color as usize]);
            total += n;
            r += n * u64::from(red5(color));
            g += n * u64::from(green5(color));
            b += n * u64::from(blue5(color));
        }
        let mean = |sum: u64| (sum as f32 / total.max(1) as f32 + 0.5).floor() as u32;
        Swatch {
            rgb: to_888(mean(r), mean(g), mean(b)),
            population: u32::try_from(total).unwrap_or(u32::MAX),
        }
    }
}

impl PartialEq for Vbox {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Vbox {}
impl PartialOrd for Vbox {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Vbox {
    /// Largest volume first; among equals, the box queued first.
    fn cmp(&self, other: &Self) -> Ordering {
        self.volume().cmp(&other.volume()).then(other.order.cmp(&self.order))
    }
}

/// `ColorCutQuantizer`: the swatches of the image, at most `max_colors`.
fn quantize(pixels: &[[u8; 3]], max_colors: usize) -> Vec<Swatch> {
    let mut histogram = vec![0u32; 1 << (3 * WORD)];
    for p in pixels {
        let [r, g, b] = p.map(|c| u32::from(c) >> (8 - WORD));
        histogram[((r << (2 * WORD)) | (g << WORD) | b) as usize] += 1;
    }
    let mut colors = Vec::new();
    for (color, count) in histogram.iter_mut().enumerate() {
        let color = color as u32;
        if *count > 0 && !allowed(to_888(red5(color), green5(color), blue5(color))) {
            *count = 0;
        }
        if *count > 0 {
            colors.push(color);
        }
    }
    if colors.len() <= max_colors {
        return colors
            .iter()
            .map(|&c| Swatch { rgb: to_888(red5(c), green5(c), blue5(c)), population: histogram[c as usize] })
            .collect();
    }
    let mut order = 0;
    let mut queue = BinaryHeap::with_capacity(max_colors);
    queue.push(Vbox::new(0, colors.len() - 1, &colors, &histogram, order));
    while queue.len() < max_colors {
        let Some(mut vbox) = queue.pop() else { break };
        if !vbox.can_split() {
            queue.push(vbox);
            break;
        }
        let split = vbox.split_point(&mut colors, &histogram);
        order += 1;
        let upper_half = Vbox::new(split + 1, vbox.upper, &colors, &histogram, order);
        vbox.upper = split;
        vbox.fit(&colors, &histogram);
        queue.push(upper_half);
        queue.push(vbox);
    }
    queue
        .into_sorted_vec()
        .iter()
        .rev()
        .map(|vbox| vbox.average(&colors, &histogram))
        .filter(|swatch| allowed(swatch.rgb))
        .collect()
}

/// Compose `lerp(color, Color.Black, fraction)`: interpolation in Oklab, back to sRGB.
pub(crate) fn towards_black(rgb: [u8; 3], fraction: f32) -> [u8; 3] {
    let keep = (1.0 - fraction).clamp(0.0, 1.0);
    let [l, a, b] = oklab(rgb);
    from_oklab([l * keep, a * keep, b * keep])
}

/// Compose `lerp(color, Color.White, fraction)` in Oklab.
pub(crate) fn towards_white(rgb: [u8; 3], fraction: f32) -> [u8; 3] {
    let t = fraction.clamp(0.0, 1.0);
    let [l, a, b] = oklab(rgb);
    from_oklab([l + (1.0 - l) * t, a * (1.0 - t), b * (1.0 - t)])
}

fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encoded(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let v = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

fn oklab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([l, a, b]: [f32; 3]) -> [u8; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
    .map(encoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(colors: &[([u8; 3], usize)]) -> Vec<[u8; 3]> {
        colors.iter().flat_map(|(rgb, n)| std::iter::repeat_n(*rgb, *n)).collect()
    }

    #[test]
    fn hsl_matches_color_utils() {
        assert_eq!(hsl([255, 0, 0]), [0.0, 1.0, 0.5]);
        assert_eq!(hsl([0, 0, 255]), [240.0, 1.0, 0.5]);
        assert_eq!(hsl([128, 128, 128])[1], 0.0);
        let [h, s, l] = hsl([255, 0, 128]);
        assert!((h - 329.88).abs() < 0.1 && s == 1.0 && (l - 0.5).abs() < 0.01);
    }

    #[test]
    fn the_filter_drops_black_white_and_skin_tones() {
        assert!(!allowed([5, 5, 5]));
        assert!(!allowed([250, 250, 250]));
        assert!(!allowed([200, 150, 120])); // skin: hue ~22, low saturation
        assert!(allowed([30, 60, 200]));
    }

    #[test]
    fn few_colours_are_kept_as_they_are() {
        let pixels = image(&[([200, 40, 40], 60), ([40, 40, 200], 30), ([0, 0, 0], 10)]);
        let swatches = quantize(&pixels, MAX_COLORS);
        assert_eq!(swatches.len(), 2, "black is filtered");
        assert!(swatches.contains(&Swatch { rgb: [200, 40, 40], population: 60 }));
    }

    #[test]
    fn many_colours_are_cut_to_sixteen() {
        let mut pixels = Vec::new();
        for r in 0..32u8 {
            for g in 0..32u8 {
                pixels.push([r * 8, g * 8, 128]);
            }
        }
        let swatches = quantize(&pixels, MAX_COLORS);
        assert!(swatches.len() <= MAX_COLORS && swatches.len() >= 10, "{}", swatches.len());
        // Every swatch stands for at least one pixel and the total does not exceed the image.
        let total: u32 = swatches.iter().map(|s| s.population).sum();
        assert!(total <= 1024 && swatches.iter().all(|s| s.population > 0));
    }

    #[test]
    fn targets_find_vibrant_and_muted_colours() {
        let pixels = image(&[
            ([230, 20, 60], 500),   // vibrant red (normal lightness)
            ([90, 10, 30], 200),    // dark vibrant
            ([120, 140, 150], 300), // muted grey-blue
            ([60, 70, 80], 100),    // dark muted
        ]);
        let palette = Palette::of_sampled(&pixels);
        assert_eq!(palette.dominant.map(|s| s.rgb), Some([224, 16, 56]));
        assert_eq!(palette.vibrant.map(|s| s.rgb), Some([224, 16, 56]));
        assert_eq!(palette.dark_vibrant.map(|s| s.rgb), Some([88, 8, 24]));
        assert_eq!(palette.muted.map(|s| s.rgb), Some([120, 136, 144]));
        assert_eq!(palette.dark_muted.map(|s| s.rgb), Some([56, 64, 80]));
        // Exclusive targets: no swatch twice.
        assert_ne!(palette.light_vibrant.map(|s| s.rgb), palette.vibrant.map(|s| s.rgb));
        assert_eq!(palette.player_color(), [88, 8, 24], "dark vibrant first");
    }

    #[test]
    fn an_empty_or_grey_image_gives_black_backgrounds() {
        let palette = Palette::of_sampled(&image(&[([0, 0, 0], 50), ([255, 255, 255], 50)]));
        assert_eq!(palette, Palette::default());
        assert_eq!(palette.player_color(), [0, 0, 0]);
        assert_eq!(palette.immersive_background(), [0, 0, 0]);
        assert_eq!(Palette::of_rgba(&[], 0, 0), Palette::default());
    }

    #[test]
    fn lighter_artwork_is_darkened_more() {
        let light = Palette::of_sampled(&image(&[([150, 200, 240], 10)])).immersive_background();
        let dark = Palette::of_sampled(&image(&[([40, 60, 120], 10)])).immersive_background();
        // Both are darker than their source, and the light one lost more lightness.
        let l = |rgb| oklab(rgb)[0];
        assert!(l(light) < l([150, 200, 240]) * 0.55);
        assert!(l(dark) > l([40, 60, 120]) * 0.4);
    }

    #[test]
    fn oklab_round_trips_and_mixes_like_compose() {
        for rgb in [[0, 0, 0], [255, 255, 255], [142, 202, 230], [200, 30, 60]] {
            assert_eq!(from_oklab(oklab(rgb)), rgb);
        }
        assert_eq!(towards_black([200, 30, 60], 1.0), [0, 0, 0]);
        assert_eq!(towards_black([200, 30, 60], 0.0), [200, 30, 60]);
        assert_eq!(towards_white([200, 30, 60], 1.0), [255, 255, 255]);
    }

    #[test]
    fn sampling_scales_to_the_palette_area() {
        let rgba = vec![7u8; 256 * 256 * 4];
        assert_eq!(sample(&rgba, 256, 256).len(), 112 * 112);
        assert_eq!(sample(&rgba[..64 * 64 * 4], 64, 64).len(), 64 * 64);
        assert!(sample(&rgba[..10], 64, 64).is_empty());
    }
}
