//! Bridge between the `psytify-design` tokens and GPUI's types. Conversions happen here once: components
//! never write a colour, a length or a font by hand, they only talk to this module.
//!
//! - colours: `col(token)` (from `[u8; 4]` to `Hsla`);
//! - lengths: `dp(v)` for token lengths, times the UI zoom ([`zoom`]); [`Ap`] for what sits on the art
//!   pixel grid (borders, ledges, sprites, the focus ring), from `art_px(scale * zoom)`;
//! - text: [`TypeStyle::type_role`] applies a type role (family, size, line height, weight, tabular
//!   figures), the pixel face snapped to its 11 px grid;
//! - fonts: [`install_fonts`] loads Inter and Departure Mono at start.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use gpui::{App, FontFeatures, FontWeight, Hsla, Pixels, SharedString, Styled, Window, px};
use psytify_design::scale::art_px;
use psytify_design::tokens::color::Rgba;
use psytify_design::tokens::type_::{self, TypeRole};

/// Colour of a token as `Hsla`, the type GPUI uses for fills, borders and text. The old monochrome palette is
/// read through [`material`]: every screen that still names a palette token draws in the reference design's dark scheme.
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
/// alpha multiplies the role's: the glass containers are translucent by design, and a palette token is
/// almost always opaque, so keeping the token's alpha alone would make them solid white.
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

/// Between two tokens at `t` (0 = `a`, 1 = `b`), mixed in sRGB: a hover tone that eases.
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let (a, b) = (material(a).bytes(), material(b).bytes());
    let lerp = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) / 255.0;
    gpui::Rgba { r: lerp(0), g: lerp(1), b: lerp(2), a: lerp(3) }.into()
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

const INTER_REGULAR: &[u8] = include_bytes!("../../design/assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../design/assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../design/assets/fonts/Inter-SemiBold.ttf");
const DEPARTURE_MONO: &[u8] = include_bytes!("../../design/assets/fonts/DepartureMono-Regular.otf");
// The Material 3 type (`psytify_design::m3::type_`): Poppins as the reference design ships it, plus the real Bold
// for weights >= 600 (GPUI does not synthesise bold), and Space Mono for monospaced labels.
const POPPINS_REGULAR: &[u8] = include_bytes!("../../design/assets/fonts/Poppins-Regular.ttf");
const POPPINS_MEDIUM: &[u8] = include_bytes!("../../design/assets/fonts/Poppins-Medium.ttf");
const POPPINS_BOLD: &[u8] = include_bytes!("../../design/assets/fonts/Poppins-Bold.ttf");
const SPACE_MONO: &[u8] = include_bytes!("../../design/assets/fonts/SpaceMono-Regular.ttf");

/// Registers Inter (400, 500, 600), Departure Mono, Poppins (400, 500, 700) and Space Mono. Call at start,
/// before opening a window. A font that does not load falls back to the system font: the error goes to
/// stderr and the app stays usable.
pub fn install_fonts(cx: &mut App) {
    let fonts = [
        INTER_REGULAR,
        INTER_MEDIUM,
        INTER_SEMIBOLD,
        DEPARTURE_MONO,
        POPPINS_REGULAR,
        POPPINS_MEDIUM,
        POPPINS_BOLD,
        SPACE_MONO,
    ];
    let blobs = fonts.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(error) = cx.text_system().add_fonts(blobs) {
        eprintln!("psytify: font non caricati: {error:#}");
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
        // Every old role is drawn in the reference design's Poppins: Medium under 600, Bold from 600; the pixel display
        // roles become a bold title at 70 % of their size.
        let (size, line) = if role.family == type_::FAMILY_PIXEL {
            let size = (role.size * 0.7).max(12.0);
            (dp(size), dp(size * 1.3))
        } else {
            (dp(role.size), dp(role.line_height))
        };
        let bold = role.weight >= 600 || role.family == type_::FAMILY_PIXEL;
        let styled = self
            .font_family(SharedString::new_static(psytify_design::m3::type_::Family::Poppins.name()))
            .text_size(size)
            .line_height(line)
            .font_weight(if bold { FontWeight::BOLD } else { FontWeight::MEDIUM });
        if role.tabular { styled.font_features(tabular_features()) } else { styled }
    }

    /// The pixel face at the Title size (wordmark, pixel numerals).
    fn pixel_type(self, tabular: bool) -> Self {
        self.type_role(if tabular { type_::TYPE_NUMERIC_PIXEL } else { type_::TYPE_WORDMARK })
    }
}

impl<T: Styled + Sized> TypeStyle for T {}

/// The text as the role asks (`Upper` and `Sentence` are copy choices; only upper case is applied here).
pub fn cased(text: &str, role: TypeRole) -> SharedString {
    // The reference design writes labels as they are (sentence case): the old upper-case roles no longer shout.
    let _ = role.case;
    text.to_owned().into()
}

/// The Material 3 system of the UI (`psytify_design::m3`, the reference design's look) in GPUI's types. Screens and the
/// `md` kit read colours, type and measures only from here.
pub mod md {
    use gpui::{FontWeight, Hsla, SharedString, Styled};
    use psytify_design::m3::{self, Scheme};
    pub use psytify_design::m3::{shape, type_};
    use psytify_design::tokens::color::Rgba;

    use super::dp;
    use crate::style::{Style, current};

    fn col(token: Rgba) -> Hsla {
        super::raw(token)
    }

    /// The app scheme in effect: the dark TonalSpot scheme from the reference design's seed (the desktop is dark
    /// first), its glass variant (translucent containers) or the AMOLED one, after the style (`crate::style`).
    pub fn scheme() -> &'static Scheme {
        crate::accent::scheme(current())
    }

    /// An opaque panel colour, for what must stay solid in every style (text on light fills, shadows).
    pub fn solid_panel() -> Rgba {
        match current() {
            Style::Material => m3::color::DESKTOP_PANEL_DARK,
            Style::Glass => m3::glass::WINDOW,
            Style::Amoled => m3::color::DESKTOP_WINDOW_DARK,
        }
    }

    /// A corner radius token (`md::shape`) in the style: glass rounds panels, menus, cards and artwork more.
    pub fn round(token: f32) -> f32 {
        if current() != Style::Glass {
            return token;
        }
        match token {
            t if t == shape::PANEL => m3::glass::RADIUS_PANEL,
            t if t == shape::MENU => m3::glass::RADIUS_MENU,
            t if t == shape::CARD => m3::glass::RADIUS_CARD,
            t if t == shape::ARTWORK => m3::glass::RADIUS_ARTWORK,
            t => t,
        }
    }

    /// The artwork glow (Home, the Now panel's cover colour, the object headers) is drawn: not in AMOLED.
    pub fn artwork_glow() -> bool {
        current() != Style::Amoled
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

    /// The black desktop window behind the panels; in glass it is clear, the backdrop shows through (the
    /// window itself paints [`window_base`] and the backdrop).
    pub fn window() -> Hsla {
        match current() {
            Style::Glass => gpui::transparent_black(),
            _ => col(m3::color::DESKTOP_WINDOW_DARK),
        }
    }

    /// The window's own fill, under everything (glass: under the backdrop).
    pub fn window_base() -> Hsla {
        match current() {
            Style::Glass => col(m3::glass::WINDOW),
            _ => col(m3::color::DESKTOP_WINDOW_DARK),
        }
    }

    /// The background a page paints (sidebar, content, Now Playing): the panel colour, black in AMOLED, clear
    /// in glass (the panel's glass is drawn by the window around the page).
    pub fn panel() -> Hsla {
        match current() {
            Style::Material => col(m3::color::DESKTOP_PANEL_DARK),
            Style::Glass => gpui::transparent_black(),
            Style::Amoled => col(m3::color::DESKTOP_WINDOW_DARK),
        }
    }

    /// The hover state layer over `content` (the reference design softens Material's ripples).
    pub fn hover_layer(content: Rgba, t: f32) -> Hsla {
        alpha(content, m3::color::RIPPLE_HOVERED * 2.5 * t)
    }

    /// The pressed state layer.
    pub fn pressed_layer(content: Rgba) -> Hsla {
        alpha(content, m3::color::RIPPLE_PRESSED * 3.0)
    }

    /// Poppins as the reference design draws it: Medium for every weight under 600 (it loads only `poppins_medium`) and
    /// the real Bold for 600 and 700 (Compose synthesises a bold there, GPUI cannot).
    fn weight(role: type_::TextRole) -> FontWeight {
        if role.weight >= type_::SEMI_BOLD { FontWeight::BOLD } else { FontWeight::MEDIUM }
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

    /// Immersive (forced dark) screens: white titles, `#A8A8A8` body.
    pub fn immersive_title() -> Hsla {
        col(m3::color::IMMERSIVE_TITLE)
    }

    pub fn immersive_body() -> Hsla {
        col(m3::color::IMMERSIVE_BODY)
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
    fn labels_keep_the_text_as_written() {
        assert_eq!(cased("Lossless", type_::TYPE_LABEL).as_ref(), "Lossless");
        assert_eq!(cased("Ciao", type_::TYPE_BODY).as_ref(), "Ciao");
    }
}
