//! Covers as GPUI textures: one global deposit, bounded, with LRU eviction.
//!
//! The core publishes only addresses (`Track::cover_url`); the frontend decides which images it needs. A
//! cover asked for the first time starts a task: `Core::artwork` fetches it from the backend and decodes it
//! on the core's runtime (an RGBA square of at most 256 px), a background thread makes two smaller versions
//! (128 and 64 px, Catmull-Rom) and the deposit keeps them as `RenderImage`. GPUI's sampler is linear and
//! 256 px at 32 or 48 dp would shimmer: the smallest version that covers the device pixels is picked. Until
//! the image is there, or if it never comes, the drawn placeholder stays (no fake image).
//!
//! A cover drawn larger than 128 device px (tiles, headers, the focus view: drawn side x zoom x scale) also
//! asks for a tier: 256 px (up to 320 device px) or 512 px. The 256 tier comes from the same answer as the small versions when it
//! is asked for before they arrive, otherwise from a request of its own; 512 always asks the core for it
//! (`Core::artwork_side`). Until a tier is ready the next smaller one is drawn.
//!
//! Bounds: [`MAX_READY`] small covers (about 80 KB each, ~10 MB), [`MAX_KNOWN`] remembered addresses
//! (failures included, never retried); tiers at most [`MAX_TIERS`] images and [`MAX_TIER_BYTES`]. An evicted
//! image goes to `retired`, and the next paint removes it from the atlas with `drop_image`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, AsyncApp, Entity, Global, RenderImage, Window};
use image::{Frame, RgbaImage, imageops};
use psytify_core::artwork::CoverPixels;
use smallvec::SmallVec;

use crate::core_model::CoreModel;

/// Small covers kept ready, at most.
pub const MAX_READY: usize = 128;
/// Remembered addresses, at most: beyond, the failures are forgotten (they may be asked again).
const MAX_KNOWN: usize = 1024;
/// Sides of the two small versions, in device pixels.
const SMALL: u32 = 64;
const MEDIUM: u32 = 128;
/// The tiers for covers drawn larger than [`MEDIUM`], in device pixels.
const TIER_256: u32 = 256;
const TIER_512: u32 = 512;
/// Tier images kept ready, at most: a full grid of large tiles on a 2560 px screen stays under it.
pub const MAX_TIERS: usize = 112;
/// Bytes of the tier images, at most (a 256 is 256 KiB, a 512 is 1 MiB).
pub const MAX_TIER_BYTES: usize = 28 * 1024 * 1024;
/// How far a tier may be stretched before the next one is asked for: a 256 serves up to 320 device px, so
/// grid tiles at scale 1.5 stay on 256 (a quarter of the bytes and no full-size decode each) and only
/// headers and the focus view ask for 512.
const TIER_STRETCH: f32 = 1.25;
/// Remembered tier requests (failed or ready), at most.
const MAX_TIERS_KNOWN: usize = 512;
/// Rotated cover textures kept ready (for genre tiles), at most.
const MAX_ROTATED: usize = 32;
/// A cover drawn this recently is never evicted: with more covers on screen than the bounds, evicting one
/// still drawn made it ask again, show its placeholder and push out another one, frame after frame (the
/// covers flickered). The bounds give way to what is on screen and are met again once it scrolls away.
const IN_USE: Duration = Duration::from_millis(1_500);

/// A ready cover: the small and the medium version, already in BGRA as the atlas wants them.
#[derive(Clone)]
pub struct CoverArt {
    small: Arc<RenderImage>,
    medium: Arc<RenderImage>,
}

impl CoverArt {
    /// The smallest version that covers `device_px` device pixels of side.
    pub fn for_device_px(&self, device_px: f32) -> Arc<RenderImage> {
        if device_px <= SMALL as f32 { Arc::clone(&self.small) } else { Arc::clone(&self.medium) }
    }
}

/// The tier a cover drawn `device_px` device pixels wide asks for, if the small versions are not enough.
pub fn tier_for(device_px: f32) -> Option<u32> {
    if !device_px.is_finite() || device_px <= MEDIUM as f32 {
        None
    } else if device_px <= TIER_256 as f32 * TIER_STRETCH {
        Some(TIER_256)
    } else {
        Some(TIER_512)
    }
}

enum Entry {
    Loading,
    Ready { art: CoverArt, used: u64, seen: Instant },
    Failed,
}

/// What the deposit knows of an address.
enum Lookup {
    Ready(CoverArt),
    /// Arriving or failed: not asked again.
    Pending,
    /// Never asked.
    Unknown,
}

enum TierEntry {
    /// `from_base`: filled by the answer of the small versions, no request of its own.
    Loading {
        from_base: bool,
    },
    Ready {
        image: Arc<RenderImage>,
        bytes: usize,
        used: u64,
        seen: Instant,
    },
    Failed,
}

struct RotatedEntry {
    image: Arc<RenderImage>,
    used: u64,
    seen: Instant,
}

/// The deposit logic, without GPUI: entries, use clock, bounds and eviction.
struct Cache {
    entries: HashMap<String, Entry>,
    /// Use clock: every access takes the next number.
    clock: u64,
    /// Evicted images, to drop from the atlas at the next paint.
    retired: Vec<Arc<RenderImage>>,
    tiers: HashMap<(String, u32), TierEntry>,
    tier_bytes: usize,
    /// Cached rotated covers keyed by `(url, dst_side_px, angle_tenths_deg)`.
    rotated: HashMap<(String, u32, i16), RotatedEntry>,
    /// How long a drawn cover is protected from eviction ([`IN_USE`]; zero in the tests of the bounds).
    in_use: Duration,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            clock: 0,
            retired: Vec::new(),
            tiers: HashMap::new(),
            tier_bytes: 0,
            rotated: HashMap::new(),
            in_use: IN_USE,
        }
    }
}

impl Cache {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn lookup(&mut self, url: &str) -> Lookup {
        let now = self.tick();
        match self.entries.get_mut(url) {
            Some(Entry::Ready { art, used, seen }) => {
                *used = now;
                *seen = Instant::now();
                Lookup::Ready(art.clone())
            }
            Some(Entry::Loading | Entry::Failed) => Lookup::Pending,
            None => Lookup::Unknown,
        }
    }

    fn begin(&mut self, url: &str) {
        self.entries.insert(url.to_owned(), Entry::Loading);
    }

    fn ready_len(&self) -> usize {
        self.entries.values().filter(|entry| matches!(entry, Entry::Ready { .. })).count()
    }

    fn store(&mut self, url: String, art: Option<CoverArt>) {
        let used = self.tick();
        let entry = match art {
            Some(art) => Entry::Ready { art, used, seen: Instant::now() },
            None => Entry::Failed,
        };
        self.entries.insert(url, entry);
        self.evict();
    }

    /// Beyond [`MAX_READY`] evicts the least recently used covers; beyond [`MAX_KNOWN`] addresses forgets
    /// the failures too.
    fn evict(&mut self) {
        while self.ready_len() > MAX_READY {
            let oldest = self
                .entries
                .iter()
                .filter_map(|(url, entry)| match entry {
                    Entry::Ready { used, seen, .. } if seen.elapsed() >= self.in_use => {
                        Some((*used, url.clone()))
                    }
                    _ => None,
                })
                .min();
            let Some((_, url)) = oldest else { break };
            if let Some(Entry::Ready { art, .. }) = self.entries.remove(&url) {
                self.retired.push(art.small);
                self.retired.push(art.medium);
            }
        }
        if self.entries.len() > MAX_KNOWN {
            self.entries.retain(|_, entry| !matches!(entry, Entry::Failed));
        }
    }

    /// The best ready tier of `url` up to `side`, and whether `side` itself was never asked for.
    fn tier_lookup(&mut self, url: &str, side: u32) -> (Option<Arc<RenderImage>>, bool) {
        let now = self.tick();
        let mut unknown = false;
        for tier in [TIER_512, TIER_256].into_iter().filter(|tier| *tier <= side) {
            match self.tiers.get_mut(&(url.to_owned(), tier)) {
                Some(TierEntry::Ready { image, used, seen, .. }) => {
                    *used = now;
                    *seen = Instant::now();
                    return (Some(Arc::clone(image)), unknown);
                }
                Some(TierEntry::Loading { .. } | TierEntry::Failed) => {}
                None => unknown |= tier == side,
            }
        }
        (None, unknown)
    }

    fn tier_begin(&mut self, url: &str, side: u32, from_base: bool) {
        self.tiers.insert((url.to_owned(), side), TierEntry::Loading { from_base });
    }

    /// The 256 tier of `url` waits for the answer of the small versions.
    fn tier_waits_on_base(&self, url: &str) -> bool {
        matches!(self.tiers.get(&(url.to_owned(), TIER_256)), Some(TierEntry::Loading { from_base: true }))
    }

    /// A tier answer. Kept only if it is still awaited: one evicted meanwhile never entered the atlas.
    fn tier_store(&mut self, url: &str, side: u32, image: Option<Arc<RenderImage>>) {
        let key = (url.to_owned(), side);
        if !matches!(self.tiers.get(&key), Some(TierEntry::Loading { .. })) {
            return;
        }
        let used = self.tick();
        let entry = match image {
            Some(image) => {
                let size = image.size(0);
                let bytes = usize::try_from(size.width.0.max(0) * size.height.0.max(0) * 4).unwrap_or(0);
                self.tier_bytes += bytes;
                TierEntry::Ready { image, bytes, used, seen: Instant::now() }
            }
            None => TierEntry::Failed,
        };
        self.tiers.insert(key, entry);
        self.tier_evict();
    }

    fn tier_ready_len(&self) -> usize {
        self.tiers.values().filter(|entry| matches!(entry, TierEntry::Ready { .. })).count()
    }

    /// Beyond [`MAX_TIERS`] images or [`MAX_TIER_BYTES`] evicts the least recently used tiers; beyond
    /// [`MAX_TIERS_KNOWN`] requests forgets the failures too.
    fn tier_evict(&mut self) {
        while self.tier_ready_len() > MAX_TIERS || self.tier_bytes > MAX_TIER_BYTES {
            let oldest = self
                .tiers
                .iter()
                .filter_map(|(key, entry)| match entry {
                    TierEntry::Ready { used, seen, .. } if seen.elapsed() >= self.in_use => {
                        Some((*used, key.clone()))
                    }
                    _ => None,
                })
                .min();
            let Some((_, key)) = oldest else { break };
            if let Some(TierEntry::Ready { image, bytes, .. }) = self.tiers.remove(&key) {
                self.tier_bytes = self.tier_bytes.saturating_sub(bytes);
                self.retired.push(image);
            }
        }
        if self.tiers.len() > MAX_TIERS_KNOWN {
            self.tiers.retain(|_, entry| !matches!(entry, TierEntry::Failed));
        }
    }

    fn rotated_lookup(&mut self, key: &(String, u32, i16)) -> Option<Arc<RenderImage>> {
        let now = self.tick();
        let entry = self.rotated.get_mut(key)?;
        entry.used = now;
        entry.seen = Instant::now();
        Some(Arc::clone(&entry.image))
    }

    fn rotated_store(&mut self, key: (String, u32, i16), image: Arc<RenderImage>) {
        let used = self.tick();
        if let Some(old) = self.rotated.insert(key, RotatedEntry { image, used, seen: Instant::now() }) {
            self.retired.push(old.image);
        }
        while self.rotated.len() > MAX_ROTATED {
            let oldest = self
                .rotated
                .iter()
                .filter_map(|(k, entry)| {
                    (entry.seen.elapsed() >= self.in_use).then_some((entry.used, k.clone()))
                })
                .min();
            let Some((_, k)) = oldest else { break };
            if let Some(old) = self.rotated.remove(&k) {
                self.retired.push(old.image);
            }
        }
    }
}

/// The global cover deposit.
pub struct Covers {
    core: Entity<CoreModel>,
    cache: Cache,
}

impl Global for Covers {}

impl Covers {
    pub fn install(cx: &mut App, core: Entity<CoreModel>) {
        cx.set_global(Self { core, cache: Cache::default() });
    }

    /// Reaches the deposit if it is installed (the gallery has none).
    fn with<R>(cx: &mut App, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        cx.has_global::<Self>().then(|| f(cx.global_mut::<Self>()))
    }

    /// The cover of `url` if it is ready. If it was never asked for it asks (once) and returns `None`: on
    /// arrival the window redraws by itself. Without a deposit (the gallery) always `None`.
    pub fn art(url: &str, cx: &mut App) -> Option<CoverArt> {
        let core = Self::with(cx, |covers| match covers.cache.lookup(url) {
            Lookup::Ready(art) => Err(Some(art)),
            Lookup::Pending => Err(None),
            Lookup::Unknown => {
                covers.cache.begin(url);
                Ok(covers.core.clone())
            }
        })?;
        let core = match core {
            Ok(core) => core,
            Err(art) => return art,
        };
        let answer = core.read(cx).artwork(url.to_owned());
        let url = url.to_owned();
        // This runs while drawing: the real work (network, decoding, resizing) happens elsewhere.
        cx.spawn(async move |cx| {
            let pixels = match answer {
                Some(answer) => answer.await.ok().flatten(),
                None => None,
            };
            // The whole image is made only for a tier that waits on this answer (set by the same draw).
            let whole = cx.update(|cx| Covers::with(cx, |covers| covers.cache.tier_waits_on_base(&url)));
            let whole = whole.unwrap_or(false);
            let built = match pixels {
                Some(pixels) => cx.background_spawn(async move { build(&pixels, whole) }).await,
                None => None,
            };
            arrived(cx, url, built);
        })
        .detach();
        None
    }

    /// The best tier of `url` for a cover drawn `device_px` device pixels wide, if one is ready; asks for
    /// the right one the first time (at most once). `None` when the small versions are enough, while
    /// nothing larger is ready, and without a deposit.
    pub fn tier(url: &str, device_px: f32, cx: &mut App) -> Option<Arc<RenderImage>> {
        let side = tier_for(device_px)?;
        let (ready, core) = Self::with(cx, |covers| {
            let (ready, unknown) = covers.cache.tier_lookup(url, side);
            if !unknown {
                return (ready, None);
            }
            // The small versions are on their way: the 256 tier rides on the same answer.
            let from_base = side == TIER_256 && matches!(covers.cache.lookup(url), Lookup::Pending);
            covers.cache.tier_begin(url, side, from_base);
            (ready, (!from_base).then(|| covers.core.clone()))
        })?;
        if let Some(core) = core {
            let answer = core.read(cx).artwork_side(url.to_owned(), side);
            let url = url.to_owned();
            cx.spawn(async move |cx| {
                let pixels = match answer {
                    Some(answer) => answer.await.ok().flatten(),
                    None => None,
                };
                let image = match pixels {
                    Some(pixels) => cx.background_spawn(async move { whole(&pixels) }).await,
                    None => None,
                };
                cx.update(|cx| {
                    Covers::with(cx, |covers| covers.cache.tier_store(&url, side, image));
                    cx.refresh_windows();
                });
            })
            .detach();
        }
        ready
    }

    /// Drops the evicted images from the atlas (to call while painting).
    pub fn drain_retired(window: &mut Window, cx: &mut App) {
        let retired = Self::with(cx, |covers| std::mem::take(&mut covers.cache.retired)).unwrap_or_default();
        for image in retired {
            // The only possible error is «unknown image»: nothing to recover.
            let _ = window.drop_image(image);
        }
    }

    /// A square cover rotated clockwise by `angle_deg` into a transparent `dst_side x dst_side`
    /// texture with rounded corners and a subtle drop shadow, cached in the deposit. Returns
    /// `(image, dst_side_device_px)` once ready.
    pub fn rotated(
        url: &str,
        cover_px: f32,
        angle_deg: f32,
        corner_radius_px: f32,
        cx: &mut App,
    ) -> Option<(Arc<RenderImage>, u32)> {
        let cover_px = cover_px.max(16.0);
        let dst_side = (cover_px * 1.48).ceil().max(24.0) as u32;
        let angle_key = (angle_deg * 10.0).round() as i16;
        let key = (url.to_owned(), dst_side, angle_key);
        if let Some(cached) = Self::with(cx, |covers| covers.cache.rotated_lookup(&key)).flatten() {
            return Some((cached, dst_side));
        }
        let art = Self::art(url, cx)?;
        let source = Self::tier(url, cover_px, cx).unwrap_or_else(|| art.for_device_px(cover_px));
        let src_size = source.size(0);
        let src_side = u32::try_from(src_size.width.0.max(0)).ok().filter(|s| *s > 0)?;
        let src_bytes = source.as_bytes(0)?;
        let bgra = rotate_cover_bgra(src_bytes, src_side, dst_side, cover_px, angle_deg, corner_radius_px)?;
        let image = Arc::new(RenderImage::new(SmallVec::from_elem(Frame::new(bgra), 1)));
        Self::with(cx, |covers| covers.cache.rotated_store(key, Arc::clone(&image)));
        Some((image, dst_side))
    }
}

/// Signed distance to an axis-aligned rounded square centred at `(0, 0)` with half-extent `half`
/// and corner radius `radius`. Negative inside, positive outside. Pure.
fn rounded_square_sdf(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    let r = radius.clamp(0.0, half);
    let inner = (half - r).max(0.0);
    let qx = x.abs() - inner;
    let qy = y.abs() - inner;
    let out_len = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    out_len + qx.max(qy).min(0.0) - r
}

/// Rotates a square BGRA cover (`src_side x src_side`) clockwise by `angle_deg` into a transparent
/// `dst_side x dst_side` BGRA buffer (straight alpha) with anti-aliased rounded corners and a subtle
/// shadow behind the card. Pure.
pub fn rotate_cover_bgra(
    src_bgra: &[u8],
    src_side: u32,
    dst_side: u32,
    cover_px: f32,
    angle_deg: f32,
    corner_radius_px: f32,
) -> Option<RgbaImage> {
    if src_side == 0 || dst_side == 0 || src_bgra.len() < (src_side as usize) * (src_side as usize) * 4 {
        return None;
    }
    let half = (cover_px * 0.5).max(1.0);
    let center = dst_side as f32 * 0.5;
    let rad = angle_deg.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let shadow_dy = (cover_px * 0.04).max(2.0);
    let shadow_blur = (cover_px * 0.12).max(4.0);
    let mut out = vec![0u8; (dst_side as usize) * (dst_side as usize) * 4];
    let max_idx = (src_side - 1) as f32;

    for py in 0..dst_side {
        let dy = (py as f32 + 0.5) - center;
        for px in 0..dst_side {
            let dx = (px as f32 + 0.5) - center;
            // Inverse-rotate into cover-local coordinates.
            let lx = dx * cos_a + dy * sin_a;
            let ly = -dx * sin_a + dy * cos_a;
            let dist = rounded_square_sdf(lx, ly, half, corner_radius_px);

            let idx = ((py as usize) * (dst_side as usize) + (px as usize)) * 4;
            if dist <= 0.75 {
                let coverage = (0.75 - dist).clamp(0.0, 1.0);
                let u = ((lx + half) / (2.0 * half) * max_idx).clamp(0.0, max_idx);
                let v = ((ly + half) / (2.0 * half) * max_idx).clamp(0.0, max_idx);
                let bgra = sample_bgra_bilinear(src_bgra, src_side, u, v);
                let a = (f32::from(bgra[3]) * coverage).round().clamp(0.0, 255.0) as u8;
                out[idx] = bgra[0];
                out[idx + 1] = bgra[1];
                out[idx + 2] = bgra[2];
                out[idx + 3] = a;
            } else {
                // Soft drop shadow beneath the card.
                let s_dx = dx;
                let s_dy = dy - shadow_dy;
                let s_lx = s_dx * cos_a + s_dy * sin_a;
                let s_ly = -s_dx * sin_a + s_dy * cos_a;
                let s_dist = rounded_square_sdf(s_lx, s_ly, half, corner_radius_px);
                if s_dist < shadow_blur {
                    let t = (1.0 - (s_dist.max(0.0) / shadow_blur)).clamp(0.0, 1.0);
                    let shadow_a = (t * t * 0.38 * 255.0).round().clamp(0.0, 255.0) as u8;
                    out[idx + 3] = shadow_a;
                }
            }
        }
    }
    RgbaImage::from_raw(dst_side, dst_side, out)
}

fn sample_bgra_bilinear(src: &[u8], side: u32, u: f32, v: f32) -> [u8; 4] {
    let x0 = (u.floor() as u32).min(side - 1);
    let y0 = (v.floor() as u32).min(side - 1);
    let x1 = (x0 + 1).min(side - 1);
    let y1 = (y0 + 1).min(side - 1);
    let fx = u - x0 as f32;
    let fy = v - y0 as f32;
    let at = |x: u32, y: u32| -> [f32; 4] {
        let i = ((y as usize) * (side as usize) + (x as usize)) * 4;
        [f32::from(src[i]), f32::from(src[i + 1]), f32::from(src[i + 2]), f32::from(src[i + 3])]
    };
    let p00 = at(x0, y0);
    let p10 = at(x1, y0);
    let p01 = at(x0, y1);
    let p11 = at(x1, y1);
    let mut out = [0u8; 4];
    for c in 0..4 {
        let top = p00[c] + (p10[c] - p00[c]) * fx;
        let bot = p01[c] + (p11[c] - p01[c]) * fx;
        let val = top + (bot - top) * fy;
        out[c] = val.round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// What one answer of the core gives: the small versions, and the 256 tier when it was waited for.
struct Built {
    art: CoverArt,
    whole: Option<Arc<RenderImage>>,
}

/// A cover arrived (or failed): it is kept and the window redraws.
fn arrived(cx: &AsyncApp, url: String, built: Option<Built>) {
    cx.update(|cx| {
        Covers::with(cx, |covers| {
            if covers.cache.tier_waits_on_base(&url) {
                let whole = built.as_ref().and_then(|built| built.whole.clone());
                covers.cache.tier_store(&url, TIER_256, whole);
            }
            covers.cache.store(url, built.map(|built| built.art));
        });
        cx.refresh_windows();
    });
}

/// The two small versions of a decoded cover, and with `whole` the whole one for the 256 tier when the
/// source is larger than the medium version. `None` if the pixels are not a valid square.
fn build(pixels: &CoverPixels, whole: bool) -> Option<Built> {
    let source = RgbaImage::from_raw(pixels.side, pixels.side, pixels.rgba.to_vec())?;
    let medium = scaled(&source, MEDIUM);
    let small = scaled(&medium, SMALL);
    let art = CoverArt { small: texture(small)?, medium: texture(medium)? };
    let whole = if whole && source.width() > MEDIUM { texture(source) } else { None };
    Some(Built { art, whole })
}

/// The whole cover, as it came from the core. `None` if the pixels are not a valid square.
fn whole(pixels: &CoverPixels) -> Option<Arc<RenderImage>> {
    texture(RgbaImage::from_raw(pixels.side, pixels.side, pixels.rgba.to_vec())?)
}

/// Resizes to a square of side `side`, if the image is larger (never enlarges).
fn scaled(image: &RgbaImage, side: u32) -> RgbaImage {
    if image.width() <= side {
        return image.clone();
    }
    imageops::resize(image, side, side, imageops::FilterType::CatmullRom)
}

/// A texture of a square RGBA image (`side` x `side`), e.g. the blurred backdrop of `ArtworkTheme`. `None` if
/// the bytes do not make that square.
pub fn square_texture(side: u32, rgba: &[u8]) -> Option<Arc<RenderImage>> {
    texture(RgbaImage::from_raw(side, side, rgba.to_vec())?)
}

/// RGBA -> BGRA as GPUI's atlas wants it.
fn texture(mut image: RgbaImage) -> Option<Arc<RenderImage>> {
    for pixel in image.as_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(SmallVec::from_elem(Frame::new(image), 1))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(side: u32) -> CoverPixels {
        CoverPixels { side, rgba: vec![200u8; (side * side * 4) as usize].into(), tint: [200, 200, 200] }
    }

    fn side_of(image: &Arc<RenderImage>) -> i32 {
        image.size(0).width.0
    }

    #[test]
    fn a_cover_gets_two_smaller_versions_and_the_right_one_is_picked() {
        let built = build(&pixels(256), true).expect("a square cover");
        let art = built.art;
        assert_eq!(side_of(&art.small), 64);
        assert_eq!(side_of(&art.medium), 128);
        assert_eq!(side_of(&art.for_device_px(48.0)), 64);
        assert_eq!(side_of(&art.for_device_px(64.0)), 64);
        assert_eq!(side_of(&art.for_device_px(72.0)), 128);
        assert_eq!(built.whole.as_ref().map(side_of), Some(256));
    }

    #[test]
    fn a_small_source_is_never_enlarged() {
        let built = build(&pixels(40), true).expect("a small cover");
        assert_eq!(side_of(&built.art.medium), 40);
        assert_eq!(side_of(&built.art.small), 40);
        assert!(built.whole.is_none(), "no tier from a source the medium version already holds");
    }

    #[test]
    fn pixels_that_do_not_fit_a_square_are_refused() {
        let broken = CoverPixels { side: 10, rgba: vec![0u8; 12].into(), tint: [0, 0, 0] };
        assert!(build(&broken, true).is_none());
    }

    #[test]
    fn the_tier_follows_the_drawn_device_pixels() {
        assert_eq!(tier_for(40.0), None);
        assert_eq!(tier_for(128.0), None);
        assert_eq!(tier_for(168.0), Some(256), "a 168 dp tile at 1x");
        assert_eq!(tier_for(256.0), Some(256));
        assert_eq!(tier_for(200.0 * 1.5), Some(256), "a stretched grid tile at scale 1.5");
        assert_eq!(tier_for(232.0 * 1.5), Some(512), "the album header at zoom 1.5");
        assert_eq!(tier_for(f32::NAN), None);
    }

    #[test]
    fn the_cache_keeps_at_most_max_ready_covers_and_retires_the_least_recent() {
        let art = build(&pixels(64), false).expect("cover").art;
        let mut cache = Cache { in_use: Duration::ZERO, ..Cache::default() };
        for n in 0..MAX_READY {
            cache.store(format!("u{n}"), Some(art.clone()));
        }
        // `u0` is the oldest, but it is used: the oldest becomes `u1`.
        assert!(matches!(cache.lookup("u0"), Lookup::Ready(_)));
        for n in 0..5 {
            cache.store(format!("new{n}"), Some(art.clone()));
        }
        assert_eq!(cache.ready_len(), MAX_READY);
        assert!(matches!(cache.lookup("u0"), Lookup::Ready(_)));
        assert!(matches!(cache.lookup("u1"), Lookup::Unknown), "evicted");
        assert!(matches!(cache.lookup("new4"), Lookup::Ready(_)));
        assert_eq!(cache.retired.len(), 10, "two images per evicted cover");
    }

    #[test]
    fn tiers_are_bounded_by_bytes_and_the_least_recent_is_retired() {
        let big = whole(&pixels(512)).expect("cover");
        let mut cache = Cache { in_use: Duration::ZERO, ..Cache::default() };
        let fits = MAX_TIER_BYTES / (512 * 512 * 4);
        for n in 0..fits {
            let url = format!("u{n}");
            cache.tier_begin(&url, TIER_512, false);
            cache.tier_store(&url, TIER_512, Some(Arc::clone(&big)));
        }
        assert_eq!(cache.tier_bytes, MAX_TIER_BYTES);
        // `u0` used now: the next one in evicts `u1`.
        assert!(cache.tier_lookup("u0", TIER_512).0.is_some());
        cache.tier_begin("new", TIER_512, false);
        cache.tier_store("new", TIER_512, Some(Arc::clone(&big)));
        assert!(cache.tier_bytes <= MAX_TIER_BYTES);
        assert!(cache.tier_lookup("u1", TIER_512).0.is_none(), "evicted");
        assert!(cache.tier_lookup("u0", TIER_512).0.is_some());
        assert_eq!(cache.retired.len(), 1);
    }

    #[test]
    fn tiers_are_bounded_by_count_too() {
        let mid = whole(&pixels(256)).expect("cover");
        let mut cache = Cache { in_use: Duration::ZERO, ..Cache::default() };
        for n in 0..=MAX_TIERS {
            let url = format!("u{n}");
            cache.tier_begin(&url, TIER_256, false);
            cache.tier_store(&url, TIER_256, Some(Arc::clone(&mid)));
        }
        assert_eq!(cache.tier_ready_len(), MAX_TIERS);
        assert!(cache.tier_lookup("u0", TIER_256).0.is_none(), "the oldest went");
    }

    #[test]
    fn a_smaller_ready_tier_stands_in_and_a_tier_is_asked_once() {
        let mid = whole(&pixels(256)).expect("cover");
        let mut cache = Cache { in_use: Duration::ZERO, ..Cache::default() };
        assert!(cache.tier_lookup("a", TIER_512).1, "never asked");
        cache.tier_begin("a", TIER_256, false);
        cache.tier_store("a", TIER_256, Some(mid));
        cache.tier_begin("a", TIER_512, false);
        let (ready, ask) = cache.tier_lookup("a", TIER_512);
        assert_eq!(ready.as_ref().map(side_of), Some(256), "the 256 while the 512 loads");
        assert!(!ask, "already asked");
        cache.tier_store("a", TIER_512, None);
        assert!(!cache.tier_lookup("a", TIER_512).1, "a failure is not asked again");
    }

    #[test]
    fn the_256_tier_rides_on_the_small_versions_and_a_late_answer_is_dropped() {
        let mut cache = Cache { in_use: Duration::ZERO, ..Cache::default() };
        cache.begin("a");
        cache.tier_begin("a", TIER_256, true);
        assert!(cache.tier_waits_on_base("a"));
        let built = build(&pixels(256), true).expect("cover");
        cache.tier_store("a", TIER_256, built.whole);
        assert!(!cache.tier_waits_on_base("a"));
        assert!(cache.tier_lookup("a", TIER_256).0.is_some());
        // An answer for a request nobody waits for is not kept.
        cache.tier_store("b", TIER_512, whole(&pixels(512)));
        assert!(cache.tier_lookup("b", TIER_512).0.is_none());
        assert_eq!(cache.tier_bytes, 256 * 256 * 4);
    }

    #[test]
    fn a_failed_or_pending_address_is_not_asked_again_and_failures_are_forgotten_in_bulk() {
        let mut cache = Cache { in_use: Duration::ZERO, ..Cache::default() };
        assert!(matches!(cache.lookup("a"), Lookup::Unknown));
        cache.begin("a");
        assert!(matches!(cache.lookup("a"), Lookup::Pending));
        cache.store("a".into(), None);
        assert!(matches!(cache.lookup("a"), Lookup::Pending), "failed: not retried");
        for n in 0..=MAX_KNOWN {
            cache.store(format!("bad{n}"), None);
        }
        assert!(cache.entries.len() <= MAX_KNOWN, "failures are forgotten beyond the bound");
    }

    #[test]
    fn covers_still_on_screen_are_not_evicted_and_the_bound_comes_back_later() {
        let art = build(&pixels(64), false).expect("cover").art;
        let mut cache = Cache::default();
        for n in 0..MAX_READY + 10 {
            cache.store(format!("u{n}"), Some(art.clone()));
        }
        // Everything was drawn just now: nothing goes, so nothing has to be asked again and flash.
        assert_eq!(cache.ready_len(), MAX_READY + 10);
        assert!(cache.retired.is_empty());
        assert!(matches!(cache.lookup("u0"), Lookup::Ready(_)));
        // Off screen for a while: the next arrival brings the deposit back to its bound.
        cache.in_use = Duration::ZERO;
        cache.store("later".to_owned(), Some(art));
        assert_eq!(cache.ready_len(), MAX_READY);
    }

    #[test]
    fn rotate_cover_bgra_rotates_with_transparent_corners_and_opaque_center() {
        let src_side = 64u32;
        let mut src = vec![0u8; (src_side * src_side * 4) as usize];
        for px in src.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[80, 140, 220, 255]);
        }
        let dst_side = 96u32;
        let rotated = rotate_cover_bgra(&src, src_side, dst_side, 60.0, 22.0, 8.0).expect("rotated");
        assert_eq!(rotated.width(), dst_side);
        assert_eq!(rotated.height(), dst_side);
        // Center pixel must stay opaque with the source colour.
        let center = rotated.get_pixel(dst_side / 2, dst_side / 2);
        assert_eq!(center.0, [80, 140, 220, 255]);
        // Outer corner of the destination canvas must be transparent.
        let corner = rotated.get_pixel(0, 0);
        assert_eq!(corner.0[3], 0);
    }
}
