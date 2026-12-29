//! Bridge between the `psytify-design` tokens and GPUI's types. Conversions happen here once: components
//! never write a colour, a length or a font by hand, they only talk to this module.
//!
//! - colours: `col(token)` (from `[u8; 4]` to `Hsla`);
//! - lengths: `dp(v)` for token lengths, times the UI zoom ([`zoom`]); [`Ap`] for what sits on the art
//!   pixel grid (borders, ledges, sprites, the focus ring), from `art_px(scale * zoom)`;
//! - text: [`TypeStyle::type_role`] applies a type role (family, size, line height, weight, tabular
//!   figures), the pixel face snapped to its 11 px grid;
//! - fonts: [`install_fonts`] loads Geist, Geist Mono and the display face, Gabarito, at start.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use gpui::{App, FontFeatures, FontWeight, Hsla, Pixels, SharedString, Styled, Window, px};
use psytify_design::identity;
use psytify_design::identity::lacquer::Display;
use psytify_design::m3::type_ as m3_type;
use psytify_design::scale::art_px;
use psytify_design::tokens::color::Rgba;
use psytify_design::tokens::type_::{self, TypeRole};

/// Colour of a token as `Hsla`, the type GPUI uses for fills, borders and text. The old monochrome palette is
/// read through [`material`]: every screen that still names a palette token draws in the world in effect.
pub fn col(token: Rgba) -> Hsla {
    raw(material(token))
}

/// The bytes of a colour as `Hsla`, as they are.
pub fn raw(token: Rgba) -> Hsla {
    let [r, g, b, a] = token.bytes();
    gpui::Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: f32::from(a) / 255.0,
    }
    .into()
}

/// The Material role that stands for a palette token; any other colour passes as it is. The token's
/// alpha multiplies the role's, so a translucent palette token stays translucent.
pub fn material(token: Rgba) -> Rgba {
    use psytify_design::tokens::color as p;
    let scheme = md::scheme();
    let rgb = |c: Rgba| (c.r(), c.g(), c.b());
    let role = match rgb(token) {
        t if t == rgb(p::DEEP_BLACK) || t == rgb(p::NEAR_BLACK) => md::solid_panel(),
        t if t == rgb(p::GRAPHITE) => scheme.surface_container_high,
        t if t == rgb(p::CHARCOAL) => scheme.surface_container_highest,
        t if t == rgb(p::IRON) => scheme.outline_variant,
        t if t == rgb(p::STONE) => scheme.outline,
        t if t == rgb(p::MEDIUM_GREY) || t == rgb(p::SOFT_GREY) => scheme.on_surface_variant,
        t if t == rgb(p::WARM_WHITE) || t == rgb(p::PURE_WHITE) => scheme.on_surface,
        t if t == rgb(p::LIME) => scheme.primary,
        t if t == rgb(p::ERROR) => scheme.error,
        _ => return token,
    };
    let alpha = u16::from(role.a()) * u16::from(token.a()) / 255;
    role.with_alpha(u8::try_from(alpha).unwrap_or(u8::MAX))
}

/// `token` with its opacity times `t` (0..=1): a fill that fades in with a hover.
pub fn fade(token: Rgba, t: f32) -> Hsla {
    let mut color = col(token);
    color.a *= t.clamp(0.0, 1.0);
    color
}

/// The UI zoom (`f32` bits): one for the process, set by the window (`set_zoom`). 1.0 until then.
static ZOOM: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// The UI zoom in effect.
pub fn zoom() -> f32 {
    f32::from_bits(ZOOM.load(Ordering::Relaxed))
}

/// Sets the UI zoom; `true` if it changed (the caller then redraws the window with `Window::refresh`, so
/// the cached views lay out again).
pub fn set_zoom(zoom: f32) -> bool {
    let zoom = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
    ZOOM.swap(zoom.to_bits(), Ordering::Relaxed) != zoom.to_bits()
}

/// A token length in dp, times the zoom (a GPUI `Pixels` is a logical pixel).
pub fn dp(value: f32) -> Pixels {
    px(value * zoom())
}

/// A shape token (`identity::shape`) in logical pixels: `r(shape::S)`. Like [`dp`], times the zoom.
pub fn r(token: f32) -> Pixels {
    dp(token)
}

/// The hairline (`identity::shape::HAIRLINE`): a whole number of device pixels, at least one, so a divider is
/// crisp at every scale (at scale 1 it is one pixel, not the two of an art pixel).
pub fn hairline(window: &Window) -> Pixels {
    hairline_at(window.scale_factor())
}

/// [`hairline`] for a scale factor (an invalid factor is 1).
pub fn hairline_at(scale: f32) -> Pixels {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let device = (identity::shape::HAIRLINE * scale).round().max(1.0);
    px(device / scale)
}

/// A logical length back in dp (bounds measured by GPUI, compared with the tokens).
pub fn to_dp(length: Pixels) -> f32 {
    f32::from(length) / zoom()
}

/// The art pixel (AP) at the window's scale and the zoom.
///
/// On screen an AP is `device` whole physical pixels (`art_px(scale * zoom)`): that keeps borders, ledges and
/// sprites crisp at any scale and zoom. Layout stays in dp; only what is drawn on the grid uses AP.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ap {
    /// Physical pixels per AP (whole, at least 1).
    pub device: u32,
    /// The window's scale factor (logical to physical).
    pub scale: f32,
}

impl Ap {
    /// For a scale factor at zoom 1 (an invalid factor is 1).
    #[cfg(test)]
    pub fn for_scale(scale: f32) -> Self {
        Self::for_scale_zoom(scale, 1.0)
    }

    /// For a scale factor and a zoom.
    pub fn for_scale_zoom(scale: f32, zoom: f32) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let zoom = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
        Self { device: art_px(scale * zoom), scale }
    }

    /// For the current window and the zoom in effect.
    pub fn of(window: &Window) -> Self {
        Self::for_scale_zoom(window.scale_factor(), zoom())
    }

    /// Logical length of one AP: `device / scale`, that is exactly `device` physical pixels.
    pub fn one(self) -> Pixels {
        px(self.device as f32 / self.scale)
    }

    /// Logical length of `n` AP.
    pub fn n(self, n: u32) -> Pixels {
        px((self.device * n) as f32 / self.scale)
    }

    /// The scale times zoom this AP was made for .
    pub fn effective(self) -> f32 {
        self.scale * zoom()
    }
}

// The identity type (D-012): Geist in the three weights the roles use (GPUI does not synthesise bold) and
// Geist Mono for times, metadata and monospaced labels. Japanese text falls back to the system font.
const GEIST_REGULAR: &[u8] = include_bytes!("../../design/assets/fonts/Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../../design/assets/fonts/Geist-Medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../../design/assets/fonts/Geist-SemiBold.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../../design/assets/fonts/GeistMono-Regular.ttf");
// The display face (D-057): Gabarito Bold and Black, its tight tracking baked into the advances (GPUI has none).
const GABARITO_BOLD: &[u8] = include_bytes!("../../design/assets/fonts/Gabarito-Bold.ttf");
pub const GABARITO_BLACK: &[u8] = include_bytes!("../../design/assets/fonts/Gabarito-Black.ttf");

/// Registers Geist (400, 500, 600), Geist Mono and Gabarito (700, 900). Call at start, before opening a window. A
/// font that does not load falls back to the system font: the error goes to stderr and the app stays usable.
pub fn install_fonts(cx: &mut App) {
    let fonts = [GEIST_REGULAR, GEIST_MEDIUM, GEIST_SEMIBOLD, GEIST_MONO, GABARITO_BOLD, GABARITO_BLACK];
    let blobs = fonts.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(error) = cx.text_system().add_fonts(blobs) {
        eprintln!("psytify: font non caricati: {error:#}");
    }
}

/// Pixel-era roles up to this size (captions, badges, kbd hints) are drawn as Geist Mono metadata.
const MONO_CAPTION_MAX: f32 = 14.0;

/// The Geist face for a CSS weight: Regular under 500, Medium under 600, SemiBold from 600 (no Bold is
/// shipped, and GPUI does not synthesise one).
pub fn geist_weight(weight: u16) -> FontWeight {
    match weight {
        0..500 => FontWeight::NORMAL,
        500..600 => FontWeight::MEDIUM,
        _ => FontWeight::SEMIBOLD,
    }
}

/// Tabular figures (`tnum`): every digit the same width, so durations and counters do not dance.
fn tabular_features() -> FontFeatures {
    static FEATURES: OnceLock<FontFeatures> = OnceLock::new();
    FEATURES.get_or_init(|| FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))).clone()
}

/// Applies a type role to a text element.
pub trait TypeStyle: Styled + Sized {
    /// Family, size, line height, weight and tabular figures of the role. Tracking does not exist in GPUI
    /// and is not applied; upper case comes from [`cased`].
    fn type_role(self, role: TypeRole) -> Self {
        // Every old role is drawn in Geist with its real weight. The pixel-era roles split: small captions
        // and badges become Geist Mono metadata at their own size, display roles a SemiBold title at 70 %.
        let pixel = role.family == type_::FAMILY_PIXEL;
        let mono = pixel && role.size <= MONO_CAPTION_MAX;
        let (family, size, line, weight) = if mono {
            (m3_type::Family::GeistMono, dp(role.size), dp(role.line_height), FontWeight::NORMAL)
        } else if pixel {
            let size = (role.size * 0.7).max(12.0);
            (m3_type::Family::Geist, dp(size), dp(size * 1.3), FontWeight::SEMIBOLD)
        } else {
            (m3_type::Family::Geist, dp(role.size), dp(role.line_height), geist_weight(role.weight))
        };
        let styled = self
            .font_family(SharedString::new_static(family.name()))
            .text_size(size)
            .line_height(line)
            .font_weight(weight);
        if role.tabular { styled.font_features(tabular_features()) } else { styled }
    }
}

impl<T: Styled + Sized> TypeStyle for T {}

/// Applies an identity type role (`identity::typography`, D-013): family, size, line height, weight, and
/// tabular figures for the two mono roles. The method is not called `id` because `Div::id` already is.
pub trait IdText: Styled + Sized {
    fn id_type(self, role: identity::typography::Role) -> Self {
        use identity::typography::Family;
        // Figures are Geist Sans with tabular digits (D-053): the mono face read as code.
        let family = if role.family == Family::GeistMono { Family::GeistSans } else { role.family };
        let styled = self
            .font_family(SharedString::new_static(family.name()))
            .text_size(dp(role.size))
            .line_height(dp(role.line))
            .font_weight(geist_weight(role.weight));
        if role.family == Family::GeistMono { styled.font_features(tabular_features()) } else { styled }
    }
}

impl<T: Styled + Sized> IdText for T {}

/// Applies a size of the display face (`identity::lacquer`, D-057).
pub trait DisplayText: Styled + Sized {
    fn display(self, role: Display) -> Self {
        self.font_family(SharedString::new_static(identity::lacquer::DISPLAY_FACE))
            .text_size(dp(role.size))
            .line_height(dp(role.line))
            .font_weight(FontWeight(f32::from(role.weight)))
    }
}

impl<T: Styled + Sized> DisplayText for T {}

/// The width of `text` in the display face at 1 dp, asked to the font itself: a title is sized to its room.
pub fn display_ems(text: &str, weight: u16, cx: &App) -> f32 {
    const PROBE: f32 = 100.0;
    let system = cx.text_system();
    let font = gpui::Font {
        weight: FontWeight(f32::from(weight)),
        ..gpui::font(SharedString::new_static(identity::lacquer::DISPLAY_FACE))
    };
    let id = system.resolve_font(&font);
    // A glyph the face lacks (Japanese, Cyrillic) comes from a system font: about one em, never too little.
    text.chars()
        .map(|c| system.advance(id, px(PROBE), c).map_or(PROBE, |a| f32::from(a.width).max(PROBE * 0.1)))
        .sum::<f32>()
        / PROBE
}

/// The room a title has: its width and height in dp, the lines it may take, and the size it never goes under.
#[derive(Clone, Copy, Debug)]
pub struct TitleRoom {
    pub width: f32,
    pub height: f32,
    pub lines: usize,
    pub least: f32,
}

/// `title` broken at its spaces into lines of even width, and the largest size of `role` at which they all fit
/// `room`. At [`TitleRoom::least`] a line may still be too long: [`title_block`] ends it with an ellipsis.
pub fn fit_title(title: &str, role: Display, room: TitleRoom, cx: &App) -> (Vec<String>, Display) {
    let width = |text: &str| display_ems(text, role.weight, cx).max(0.1);
    let size_of = |lines: &[String]| {
        let widest = lines.iter().map(|line| width(line)).fold(0.1, f32::max);
        let tall = room.height / (lines.len() as f32 * role.line / role.size);
        (room.width / widest).min(tall).min(role.size)
    };
    let whole = vec![title.to_owned()];
    let mut best = (size_of(&whole), whole);
    for count in 2..=room.lines {
        let broken = break_even(title, count, &width);
        // A title on one line is read at once: more lines only when they make it clearly bigger.
        if broken.len() == count {
            let size = size_of(&broken);
            if size > best.0 * 1.12 {
                best = (size, broken);
            }
        }
    }
    (best.1, role.at(best.0.max(room.least)))
}

/// A title set by [`fit_title`], a line at a time. Its lines are tighter than the letters are tall, so nothing clips
/// them unless one is really too long for `width` dp.
pub fn title_block(lines: Vec<String>, size: Display, width: f32, color: Hsla, cx: &App) -> gpui::Div {
    use gpui::ParentElement as _;
    let long = |line: &str| display_ems(line, size.weight, cx) * size.size > width + 1.0;
    // The tails of the last line go under its box: what follows keeps clear of them.
    let tails = size.size * 0.08;
    let mut block = gpui::div().flex().flex_col().pb(dp(tails)).display(size).text_color(color);
    for line in lines {
        let row = gpui::div().whitespace_nowrap();
        let row =
            if long(&line) { row.w(dp(width)).line_height(dp(size.size * 1.24)).truncate() } else { row };
        block = block.child(row.child(line));
    }
    block
}

/// The lines `text` takes in the display face at `size` across `width` dp.
pub fn wrapped_lines(text: &str, size: Display, width: f32, cx: &App) -> usize {
    let ems = width / size.size;
    let space = display_ems(" ", size.weight, cx);
    let (mut lines, mut used) = (1, 0.0_f32);
    for word in text.split_whitespace() {
        let wide = display_ems(word, size.weight, cx);
        if used > 0.0 && used + space + wide > ems {
            lines += 1;
            used = wide;
        } else {
            used += if used > 0.0 { space + wide } else { wide };
        }
    }
    lines
}

/// The words of `title` in at most `count` lines, the widest as narrow as possible.
fn break_even(title: &str, count: usize, width: &impl Fn(&str) -> f32) -> Vec<String> {
    let words: Vec<&str> = title.split_whitespace().collect();
    let fill = |limit: f32| {
        let mut out: Vec<String> = Vec::new();
        for word in &words {
            let joined = out.last().map(|line| format!("{line} {word}"));
            match joined {
                Some(joined) if width(&joined) <= limit => {
                    out.pop();
                    out.push(joined);
                }
                _ => out.push((*word).to_owned()),
            }
        }
        out
    };
    let (mut low, mut high) = (0.0_f32, width(title));
    for _ in 0..14 {
        let middle = (low + high) / 2.0;
        if fill(middle).len() <= count { high = middle } else { low = middle }
    }
    fill(high)
}

/// The text as the role asks (`Upper` and `Sentence` are copy choices; only upper case is applied here).
pub fn cased(text: &str, role: TypeRole) -> SharedString {
    // The reference design writes labels as they are (sentence case): the old upper-case roles no longer shout.
    let _ = role.case;
    text.to_owned().into()
}

/// The colours, type and measures of the UI in GPUI's types: the Material roles of the world in effect
/// (`crate::world`) and what things are made of in it. Screens and the `md` kit read them only from here.
pub mod md {
    use gpui::{FontWeight, Hsla, SharedString, Styled};
    use psytify_design::identity::world::Planes;
    use psytify_design::m3::{self, Scheme};
    pub use psytify_design::m3::{shape, type_};
    use psytify_design::tokens::color::Rgba;

    use super::dp;

    fn col(token: Rgba) -> Hsla {
        super::raw(token)
    }

    /// Every Material role, in the world the window is in and under its light.
    pub fn scheme() -> &'static Scheme {
        crate::world::scheme()
    }

    /// What things are made of there.
    pub fn planes() -> &'static Planes {
        crate::world::planes()
    }

    /// An opaque slab colour, for what must stay solid over anything (menus, dialogs, tooltips).
    pub fn solid_panel() -> Rgba {
        planes().slab
    }

    /// A scheme role as `Hsla` (`md::c(scheme().primary)`).
    pub fn c(token: Rgba) -> Hsla {
        super::raw(token)
    }

    /// A colour with its alpha times `alpha`.
    pub fn alpha(token: Rgba, alpha: f32) -> Hsla {
        let mut color = col(token);
        color.a *= alpha.clamp(0.0, 1.0);
        color
    }

    /// An `Hsla` between two colours (sRGB), for the 500 ms colour fades.
    pub fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        let (a, b) = (a.bytes(), b.bytes());
        let mix = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8;
        Rgba([mix(0), mix(1), mix(2), mix(3)])
    }

    pub fn on_surface() -> Hsla {
        col(scheme().on_surface)
    }

    pub fn on_surface_variant() -> Hsla {
        col(scheme().on_surface_variant)
    }

    pub fn primary() -> Hsla {
        col(scheme().primary)
    }

    /// Second text and idle glyphs: the world's own deep tone by day, a cool light by night. Never a grey.
    pub fn soft() -> Hsla {
        col(scheme().on_surface_variant)
    }

    /// What fills the window: porcelain by day, black lacquer by night, the world itself in full screen by day.
    pub fn room() -> Hsla {
        col(planes().room)
    }

    /// The hover state layer over `content` (the reference design softens Material's ripples).
    pub fn hover_layer(content: Rgba, t: f32) -> Hsla {
        alpha(content, m3::color::RIPPLE_HOVERED * 2.5 * t)
    }

    /// The pressed state layer.
    pub fn pressed_layer(content: Rgba) -> Hsla {
        alpha(content, m3::color::RIPPLE_PRESSED * 3.0)
    }

    /// The Geist face of the role's weight (700 is drawn SemiBold, the heaviest face shipped).
    fn weight(role: type_::TextRole) -> FontWeight {
        super::geist_weight(role.weight)
    }

    /// Applies a Material type role to a text element (family, size, natural line height, weight).
    pub trait MdText: Styled + Sized {
        fn md(self, role: type_::TextRole) -> Self {
            self.font_family(SharedString::new_static(role.family.name()))
                .text_size(dp(role.size))
                .line_height(dp(role.line_height))
                .font_weight(weight(role))
        }

        /// A role at another size (the reference design's compact chips: 12 sp).
        fn md_sized(self, role: type_::TextRole, size: f32) -> Self {
            self.md(role).text_size(dp(size)).line_height(dp(size * role.family.line_factor()))
        }
    }

    impl<T: Styled + Sized> MdText for T {}

    /// Title text (`onBackground`) and body text (`onSurfaceVariant`), as `Typo.kt` colours them.
    pub fn title_color() -> Hsla {
        col(scheme().on_background)
    }

    pub fn body_color() -> Hsla {
        col(scheme().on_surface_variant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psytify_design::tokens::color::{LIME, SCRIM, WARM_WHITE};

    #[test]
    fn tokens_convert_to_the_same_srgb_values() {
        let rgba: gpui::Rgba = raw(WARM_WHITE).into();
        assert!((rgba.r - 236.0 / 255.0).abs() < 1e-3);
        assert!((rgba.g - 232.0 / 255.0).abs() < 1e-3);
        assert!((rgba.b - 224.0 / 255.0).abs() < 1e-3);
        assert!((rgba.a - 1.0).abs() < 1e-6);
        // The palette reads as the Material roles; other colours pass untouched.
        // The scheme in effect: the Psytify identity scheme unless another accent was chosen.
        let scheme = md::scheme();
        assert_eq!(material(WARM_WHITE), scheme.on_surface);
        assert_eq!(material(LIME), scheme.primary);
        assert_eq!(material(Rgba::rgb(1, 2, 3)), Rgba::rgb(1, 2, 3));
        // The one translucent colour stays translucent.
        assert!(col(SCRIM).a < 1.0);
        assert!(col(LIME).a > 0.99);
    }

    #[test]
    fn ap_is_a_whole_number_of_device_pixels_at_any_scale() {
        for scale in [1.0_f32, 1.1, 1.25, 1.5, 1.7, 2.0, 3.0] {
            let ap = Ap::for_scale(scale);
            assert!(ap.device >= 1);
            let device_px = f32::from(ap.one()) * scale;
            assert!((device_px - ap.device as f32).abs() < 1e-3, "scale {scale}");
            assert!((f32::from(ap.n(12)) * scale - (12 * ap.device) as f32).abs() < 1e-2);
        }
        assert_eq!(Ap::for_scale(1.5).device, 3);
        assert_eq!(Ap::for_scale(f32::NAN).device, 2);
    }

    #[test]
    fn the_art_pixel_follows_scale_times_zoom() {
        assert_eq!(Ap::for_scale_zoom(1.0, 1.5).device, 3);
        assert_eq!(Ap::for_scale_zoom(1.0, 1.125).device, 2);
        assert_eq!(Ap::for_scale_zoom(2.0, 1.25).device, 5);
        let ap = Ap::for_scale_zoom(1.0, 1.5);
        assert!((f32::from(ap.n(2)) - 6.0).abs() < 1e-4, "2 AP = 6 physical pixels at scale 1");
    }

    #[test]
    fn the_material_roles_convert_and_fade() {
        let primary: gpui::Rgba = md::primary().into();
        let [r, g, b, _] = md::scheme().primary.bytes();
        assert!((primary.r - f32::from(r) / 255.0).abs() < 1e-3);
        assert!((primary.g - f32::from(g) / 255.0).abs() < 1e-3);
        assert!((primary.b - f32::from(b) / 255.0).abs() < 1e-3);
        let (a, b) = (Rgba::rgb(0, 0, 0), Rgba::rgb(200, 100, 50));
        assert_eq!(md::lerp(a, b, 0.0), a);
        assert_eq!(md::lerp(a, b, 1.0), b);
        assert_eq!(md::lerp(a, b, 0.5), Rgba::rgb(100, 50, 25));
    }

    #[test]
    fn the_hairline_is_a_whole_number_of_device_pixels_never_two_at_scale_one() {
        for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0, f32::NAN] {
            let s = if scale.is_finite() { scale } else { 1.0 };
            let device = f32::from(hairline_at(scale)) * s;
            assert!((device - device.round()).abs() < 1e-3 && device >= 1.0, "scale {scale}");
        }
        assert!((f32::from(hairline_at(1.0)) - 1.0).abs() < 1e-6);
        assert!((f32::from(hairline_at(2.0)) - 1.0).abs() < 1e-6, "scale 2: two device pixels, one dp");
        assert!((f32::from(hairline_at(1.25)) - 0.8).abs() < 1e-6, "scale 1.25: one device pixel");
    }

    #[test]
    fn labels_keep_the_text_as_written() {
        assert_eq!(cased("Lossless", type_::TYPE_LABEL).as_ref(), "Lossless");
        assert_eq!(cased("Ciao", type_::TYPE_BODY).as_ref(), "Ciao");
    }
}
