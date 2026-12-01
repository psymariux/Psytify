//! Material 3 colour schemes. The app scheme is generated from the seed [`SEED`] with the TonalSpot
//! variant, as the reference design does at runtime with MaterialKolor (`ui/theme/Theme.kt`:
//! `rememberDynamicColorScheme(seed, isDark, isAmoled, style = PaletteStyle.TonalSpot)`, default
//! contrast, colour spec 2021). [`DARK`], [`LIGHT`] and [`AMOLED`] are those schemes as constants; a
//! test regenerates them. [`Scheme::from_seed`] builds the same from any seed (the artwork's).

use material_colors::color::Argb;
use material_colors::dynamic_color::{DynamicScheme, Variant as McVariant};
use material_colors::quantize::{Quantizer, QuantizerCelebi};
use material_colors::score::Score;

use crate::tokens::color::Rgba;

/// the brand seed (`ui/theme/Color.kt`: `seed = Color(0xFF8ECAE6)`).
pub const SEED: Rgba = Rgba::rgb(0x8E, 0xCA, 0xE6);

/// The dynamic-colour variants Psytify uses: TonalSpot for the app (the reference design's `AppTheme`), Vibrant
/// for the M3 Expressive player and Wrapped (`PaletteStyle.Vibrant`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Variant {
    TonalSpot,
    Vibrant,
}

/// Light or dark. AMOLED is dark with black page ([`Scheme::amoled`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Brightness {
    Light,
    Dark,
}

macro_rules! scheme {
    ($($role:ident),* $(,)?) => {
        /// Every Material 3 colour role (Compose `ColorScheme`, fixed roles included), opaque sRGB.
        /// Field names are the Compose names in snake case.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct Scheme {
            $(pub $role: Rgba,)*
        }

        impl Scheme {
            /// Number of roles.
            pub const ROLE_COUNT: usize = [$(stringify!($role)),*].len();

            /// `(snake_case name, colour)` of every role, in the Compose `ColorScheme` order.
            pub fn roles(&self) -> [(&'static str, Rgba); Self::ROLE_COUNT] {
                [$((stringify!($role), self.$role)),*]
            }

            /// The scheme material-color-utilities computes for a dynamic scheme.
            fn from_dynamic(scheme: &DynamicScheme) -> Self {
                Self { $($role: rgba(scheme.$role()),)* }
            }
        }
    };
}

/// Calls `$callback!(primary, on_primary, ...)` with every role of [`Scheme`] in order, so another crate
/// (the UniFFI record in `mobile/`) can declare the same fields without copying the list.
#[macro_export]
macro_rules! m3_roles {
    ($callback:ident) => {
        $callback!(
            primary,
            on_primary,
            primary_container,
            on_primary_container,
            inverse_primary,
            secondary,
            on_secondary,
            secondary_container,
            on_secondary_container,
            tertiary,
            on_tertiary,
            tertiary_container,
            on_tertiary_container,
            background,
            on_background,
            surface,
            on_surface,
            surface_variant,
            on_surface_variant,
            surface_tint,
            inverse_surface,
            inverse_on_surface,
            error,
            on_error,
            error_container,
            on_error_container,
            outline,
            outline_variant,
            scrim,
            surface_bright,
            surface_dim,
            surface_container,
            surface_container_high,
            surface_container_highest,
            surface_container_low,
            surface_container_lowest,
            primary_fixed,
            primary_fixed_dim,
            on_primary_fixed,
            on_primary_fixed_variant,
            secondary_fixed,
            secondary_fixed_dim,
            on_secondary_fixed,
            on_secondary_fixed_variant,
            tertiary_fixed,
            tertiary_fixed_dim,
            on_tertiary_fixed,
            on_tertiary_fixed_variant,
        );
    };
}

m3_roles!(scheme);

fn rgba(argb: Argb) -> Rgba {
    Rgba::rgb(argb.red, argb.green, argb.blue)
}

fn argb(color: Rgba) -> Argb {
    Argb::new(255, color.r(), color.g(), color.b())
}

impl Scheme {
    /// The raw scheme material-color-utilities generates for `seed` (standard contrast, spec 2021).
    pub fn generated(seed: Rgba, brightness: Brightness, variant: Variant) -> Self {
        let variant = match variant {
            Variant::TonalSpot => McVariant::TonalSpot,
            Variant::Vibrant => McVariant::Vibrant,
        };
        let dynamic = DynamicScheme::by_variant(argb(seed), &variant, brightness == Brightness::Dark, None);
        Self::from_dynamic(&dynamic)
    }

    /// The scheme the reference design's `AppTheme` shows for `seed`: the generated one, with the light theme's
    /// surfaces pinned to a neutral grey ramp ([`Scheme::with_neutral_light_surfaces`]).
    pub fn from_seed(seed: Rgba, brightness: Brightness, variant: Variant) -> Self {
        let scheme = Self::generated(seed, brightness, variant);
        match brightness {
            Brightness::Dark => scheme,
            Brightness::Light => scheme.with_neutral_light_surfaces(),
        }
    }

    /// The reference design's `withNeutralLightSurfaces` (`ui/theme/Theme.kt`): light page `#FAFAFA` and grey
    /// containers without the seed's tint; primary, secondary and tertiary stay seed-derived.
    pub const fn with_neutral_light_surfaces(self) -> Self {
        Self {
            background: Rgba::rgb(0xFA, 0xFA, 0xFA),
            on_background: Rgba::rgb(0x1B, 0x1B, 0x1B),
            surface: Rgba::rgb(0xFA, 0xFA, 0xFA),
            on_surface: Rgba::rgb(0x1B, 0x1B, 0x1B),
            surface_variant: Rgba::rgb(0xE2, 0xE2, 0xE2),
            on_surface_variant: Rgba::rgb(0x47, 0x47, 0x47),
            surface_tint: self.primary,
            surface_bright: Rgba::rgb(0xFF, 0xFF, 0xFF),
            surface_dim: Rgba::rgb(0xDA, 0xDA, 0xDA),
            surface_container_lowest: Rgba::rgb(0xFF, 0xFF, 0xFF),
            surface_container_low: Rgba::rgb(0xF7, 0xF7, 0xF7),
            surface_container: Rgba::rgb(0xF1, 0xF1, 0xF1),
            surface_container_high: Rgba::rgb(0xEC, 0xEC, 0xEC),
            surface_container_highest: Rgba::rgb(0xE6, 0xE6, 0xE6),
            outline: Rgba::rgb(0x77, 0x77, 0x77),
            outline_variant: Rgba::rgb(0xC7, 0xC7, 0xC7),
            inverse_surface: Rgba::rgb(0x30, 0x30, 0x30),
            inverse_on_surface: Rgba::rgb(0xF1, 0xF1, 0xF1),
            ..self
        }
    }

    /// MaterialKolor's `isAmoled` on a dark scheme: background and surface black, their text white.
    pub const fn amoled(self) -> Self {
        Self {
            background: Rgba::rgb(0, 0, 0),
            on_background: Rgba::rgb(0xFF, 0xFF, 0xFF),
            surface: Rgba::rgb(0, 0, 0),
            on_surface: Rgba::rgb(0xFF, 0xFF, 0xFF),
            ..self
        }
    }
}

/// The source colour Material picks for a theme from an image (MaterialKolor's `themeColorOrNull`:
/// Celebi quantizer to 128 colours, then `Score`). `pixels` holds `[R, G, B, A]` pixels; the reference design scores
/// a 112 x 112 copy. `None` when no colour is suitable (greys, near-black): the caller keeps [`SEED`].
pub fn seed_from_pixels(pixels: &[u8]) -> Option<Rgba> {
    let argbs: Vec<Argb> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] == 255)
        .map(|p| Argb::new(255, p[0], p[1], p[2]))
        .collect();
    if argbs.is_empty() {
        return None;
    }
    let quantized = QuantizerCelebi::quantize(&argbs, 128);
    // A transparent fallback cannot come out of opaque pixels: it marks «nothing suitable».
    let none = Argb::new(0, 0, 0, 0);
    let ranked = Score::score(&quantized.color_to_count, Some(1), Some(none), Some(true));
    ranked.first().copied().filter(|first| *first != none).map(rgba)
}

/// The app's dark scheme (the reference design's default theme mode).
pub const DARK: Scheme = Scheme {
    primary: Rgba::rgb(0x8B, 0xD0, 0xEF),
    on_primary: Rgba::rgb(0x00, 0x35, 0x46),
    primary_container: Rgba::rgb(0x00, 0x4D, 0x64),
    on_primary_container: Rgba::rgb(0xBD, 0xE9, 0xFF),
    inverse_primary: Rgba::rgb(0x11, 0x66, 0x82),
    secondary: Rgba::rgb(0xB4, 0xCA, 0xD6),
    on_secondary: Rgba::rgb(0x1F, 0x33, 0x3C),
    secondary_container: Rgba::rgb(0x35, 0x4A, 0x53),
    on_secondary_container: Rgba::rgb(0xD0, 0xE6, 0xF2),
    tertiary: Rgba::rgb(0xC6, 0xC2, 0xEA),
    on_tertiary: Rgba::rgb(0x2E, 0x2D, 0x4D),
    tertiary_container: Rgba::rgb(0x45, 0x43, 0x64),
    on_tertiary_container: Rgba::rgb(0xE3, 0xDF, 0xFF),
    background: Rgba::rgb(0x0F, 0x14, 0x17),
    on_background: Rgba::rgb(0xDF, 0xE3, 0xE7),
    surface: Rgba::rgb(0x0F, 0x14, 0x17),
    on_surface: Rgba::rgb(0xDF, 0xE3, 0xE7),
    surface_variant: Rgba::rgb(0x40, 0x48, 0x4C),
    on_surface_variant: Rgba::rgb(0xC0, 0xC8, 0xCD),
    surface_tint: Rgba::rgb(0x8B, 0xD0, 0xEF),
    inverse_surface: Rgba::rgb(0xDF, 0xE3, 0xE7),
    inverse_on_surface: Rgba::rgb(0x2C, 0x31, 0x34),
    error: Rgba::rgb(0xFF, 0xB4, 0xAB),
    on_error: Rgba::rgb(0x69, 0x00, 0x05),
    error_container: Rgba::rgb(0x93, 0x00, 0x0A),
    on_error_container: Rgba::rgb(0xFF, 0xDA, 0xD6),
    outline: Rgba::rgb(0x8A, 0x92, 0x97),
    outline_variant: Rgba::rgb(0x40, 0x48, 0x4C),
    scrim: Rgba::rgb(0x00, 0x00, 0x00),
    surface_bright: Rgba::rgb(0x35, 0x3A, 0x3D),
    surface_dim: Rgba::rgb(0x0F, 0x14, 0x17),
    surface_container: Rgba::rgb(0x1B, 0x20, 0x23),
    surface_container_high: Rgba::rgb(0x26, 0x2B, 0x2D),
    surface_container_highest: Rgba::rgb(0x30, 0x35, 0x38),
    surface_container_low: Rgba::rgb(0x17, 0x1C, 0x1F),
    surface_container_lowest: Rgba::rgb(0x0A, 0x0F, 0x11),
    primary_fixed: Rgba::rgb(0xBD, 0xE9, 0xFF),
    primary_fixed_dim: Rgba::rgb(0x8B, 0xD0, 0xEF),
    on_primary_fixed: Rgba::rgb(0x00, 0x1F, 0x2A),
    on_primary_fixed_variant: Rgba::rgb(0x00, 0x4D, 0x64),
    secondary_fixed: Rgba::rgb(0xD0, 0xE6, 0xF2),
    secondary_fixed_dim: Rgba::rgb(0xB4, 0xCA, 0xD6),
    on_secondary_fixed: Rgba::rgb(0x08, 0x1E, 0x27),
    on_secondary_fixed_variant: Rgba::rgb(0x35, 0x4A, 0x53),
    tertiary_fixed: Rgba::rgb(0xE3, 0xDF, 0xFF),
    tertiary_fixed_dim: Rgba::rgb(0xC6, 0xC2, 0xEA),
    on_tertiary_fixed: Rgba::rgb(0x19, 0x18, 0x36),
    on_tertiary_fixed_variant: Rgba::rgb(0x45, 0x43, 0x64),
};

/// The app's light scheme (generated, then [`Scheme::with_neutral_light_surfaces`]).
pub const LIGHT: Scheme = Scheme {
    primary: Rgba::rgb(0x11, 0x66, 0x82),
    on_primary: Rgba::rgb(0xFF, 0xFF, 0xFF),
    primary_container: Rgba::rgb(0xBD, 0xE9, 0xFF),
    on_primary_container: Rgba::rgb(0x00, 0x1F, 0x2A),
    inverse_primary: Rgba::rgb(0x8B, 0xD0, 0xEF),
    secondary: Rgba::rgb(0x4D, 0x61, 0x6C),
    on_secondary: Rgba::rgb(0xFF, 0xFF, 0xFF),
    secondary_container: Rgba::rgb(0xD0, 0xE6, 0xF2),
    on_secondary_container: Rgba::rgb(0x08, 0x1E, 0x27),
    tertiary: Rgba::rgb(0x5D, 0x5B, 0x7D),
    on_tertiary: Rgba::rgb(0xFF, 0xFF, 0xFF),
    tertiary_container: Rgba::rgb(0xE3, 0xDF, 0xFF),
    on_tertiary_container: Rgba::rgb(0x19, 0x18, 0x36),
    background: Rgba::rgb(0xFA, 0xFA, 0xFA),
    on_background: Rgba::rgb(0x1B, 0x1B, 0x1B),
    surface: Rgba::rgb(0xFA, 0xFA, 0xFA),
    on_surface: Rgba::rgb(0x1B, 0x1B, 0x1B),
    surface_variant: Rgba::rgb(0xE2, 0xE2, 0xE2),
    on_surface_variant: Rgba::rgb(0x47, 0x47, 0x47),
    surface_tint: Rgba::rgb(0x11, 0x66, 0x82),
    inverse_surface: Rgba::rgb(0x30, 0x30, 0x30),
    inverse_on_surface: Rgba::rgb(0xF1, 0xF1, 0xF1),
    error: Rgba::rgb(0xBA, 0x1A, 0x1A),
    on_error: Rgba::rgb(0xFF, 0xFF, 0xFF),
    error_container: Rgba::rgb(0xFF, 0xDA, 0xD6),
    on_error_container: Rgba::rgb(0x41, 0x00, 0x02),
    outline: Rgba::rgb(0x77, 0x77, 0x77),
    outline_variant: Rgba::rgb(0xC7, 0xC7, 0xC7),
    scrim: Rgba::rgb(0x00, 0x00, 0x00),
    surface_bright: Rgba::rgb(0xFF, 0xFF, 0xFF),
    surface_dim: Rgba::rgb(0xDA, 0xDA, 0xDA),
    surface_container: Rgba::rgb(0xF1, 0xF1, 0xF1),
    surface_container_high: Rgba::rgb(0xEC, 0xEC, 0xEC),
    surface_container_highest: Rgba::rgb(0xE6, 0xE6, 0xE6),
    surface_container_low: Rgba::rgb(0xF7, 0xF7, 0xF7),
    surface_container_lowest: Rgba::rgb(0xFF, 0xFF, 0xFF),
    primary_fixed: Rgba::rgb(0xBD, 0xE9, 0xFF),
    primary_fixed_dim: Rgba::rgb(0x8B, 0xD0, 0xEF),
    on_primary_fixed: Rgba::rgb(0x00, 0x1F, 0x2A),
    on_primary_fixed_variant: Rgba::rgb(0x00, 0x4D, 0x64),
    secondary_fixed: Rgba::rgb(0xD0, 0xE6, 0xF2),
    secondary_fixed_dim: Rgba::rgb(0xB4, 0xCA, 0xD6),
    on_secondary_fixed: Rgba::rgb(0x08, 0x1E, 0x27),
    on_secondary_fixed_variant: Rgba::rgb(0x35, 0x4A, 0x53),
    tertiary_fixed: Rgba::rgb(0xE3, 0xDF, 0xFF),
    tertiary_fixed_dim: Rgba::rgb(0xC6, 0xC2, 0xEA),
    on_tertiary_fixed: Rgba::rgb(0x19, 0x18, 0x36),
    on_tertiary_fixed_variant: Rgba::rgb(0x45, 0x43, 0x64),
};

/// The AMOLED theme: [`DARK`] with a black page.
pub const AMOLED: Scheme = DARK.amoled();

#[cfg(test)]
mod tests {
    use super::*;

    /// The Rust literal of a scheme, printed when a constant is stale.
    fn literal(name: &str, scheme: &Scheme) -> String {
        let mut out = format!("pub const {name}: Scheme = Scheme {{\n");
        for (role, c) in scheme.roles() {
            out.push_str(&format!(
                "    {role}: Rgba::rgb(0x{:02X}, 0x{:02X}, 0x{:02X}),\n",
                c.r(),
                c.g(),
                c.b()
            ));
        }
        out.push_str("};\n");
        out
    }

    #[test]
    fn the_static_schemes_are_the_generated_ones() {
        let dark = Scheme::from_seed(SEED, Brightness::Dark, Variant::TonalSpot);
        let light = Scheme::from_seed(SEED, Brightness::Light, Variant::TonalSpot);
        assert!(DARK == dark, "stale DARK:\n{}", literal("DARK", &dark));
        assert!(LIGHT == light, "stale LIGHT:\n{}", literal("LIGHT", &light));
        assert_eq!(AMOLED.background, Rgba::rgb(0, 0, 0));
        assert_eq!(AMOLED.on_surface, Rgba::rgb(255, 255, 255));
        assert_eq!(AMOLED.primary, DARK.primary);
    }

    /// Values from an independent port (Python `materialyoucolor` 3.1.0, `SchemeTonalSpot`, spec 2021,
    /// seed `#8ECAE6`), checked on 2026-11-29: the Rust crate agrees with it role by role.
    #[test]
    fn matches_an_independent_port_of_material_color_utilities() {
        let hex = |c: Rgba| c.hex();
        let dark = [
            (DARK.primary, 0x8BD0EF),
            (DARK.on_primary, 0x003546),
            (DARK.primary_container, 0x004D64),
            (DARK.secondary, 0xB4CAD6),
            (DARK.tertiary, 0xC6C2EA),
            (DARK.background, 0x0F1417),
            (DARK.on_surface_variant, 0xC0C8CD),
            (DARK.surface_container, 0x1B2023),
            (DARK.surface_container_highest, 0x303538),
            (DARK.outline, 0x8A9297),
            (DARK.outline_variant, 0x40484C),
            (DARK.inverse_primary, 0x116682),
            (DARK.error, 0xFFB4AB),
        ];
        for (color, expected) in dark {
            assert_eq!(hex(color), expected, "{color:?}");
        }
        let light = Scheme::generated(SEED, Brightness::Light, Variant::TonalSpot);
        for (color, expected) in [
            (light.primary, 0x116682),
            (light.secondary, 0x4D616C),
            (light.tertiary, 0x5D5B7D),
            (light.background, 0xF6FAFD),
            (light.surface_container, 0xEAEEF2),
            (light.outline, 0x70787D),
            (light.error, 0xBA1A1A),
        ] {
            assert_eq!(hex(color), expected, "{color:?}");
        }
    }

    #[test]
    fn tonal_spot_keeps_the_seed_hue_in_primary() {
        use material_colors::hct::Hct;
        let seed_hue = Hct::new(argb(SEED)).get_hue();
        let primary = Hct::new(argb(DARK.primary));
        assert!((primary.get_hue() - seed_hue).abs() < 3.0, "{} vs {seed_hue}", primary.get_hue());
        // Dark primary is tone 80, the page tone 6.
        assert!((primary.get_tone() - 80.0).abs() < 1.0);
        assert!((Hct::new(argb(DARK.background)).get_tone() - 6.0).abs() < 1.0);
    }

    #[test]
    fn light_surfaces_are_neutral_grey() {
        for c in [LIGHT.background, LIGHT.surface_container, LIGHT.outline] {
            assert!(c.r() == c.g() && c.g() == c.b(), "{c:?}");
        }
        assert_eq!(LIGHT.surface_tint, LIGHT.primary);
        assert_eq!(Scheme::generated(SEED, Brightness::Light, Variant::TonalSpot).primary, LIGHT.primary);
    }

    #[test]
    fn vibrant_is_more_colourful_than_tonal_spot() {
        use material_colors::hct::Hct;
        let red = Rgba::rgb(0xC0, 0x30, 0x30);
        let tonal = Scheme::generated(red, Brightness::Dark, Variant::TonalSpot);
        let vibrant = Scheme::generated(red, Brightness::Dark, Variant::Vibrant);
        let chroma = |c: Rgba| Hct::new(argb(c)).get_chroma();
        assert!(chroma(vibrant.primary_container) > chroma(tonal.primary_container));
        assert!(chroma(vibrant.secondary) > chroma(tonal.secondary));
    }

    #[test]
    fn the_seed_of_an_image_is_its_main_colour() {
        // Three quarters blue, one quarter grey: the grey is filtered out.
        let mut pixels = Vec::new();
        for i in 0..400 {
            pixels.extend_from_slice(if i % 4 == 0 { &[128, 128, 128, 255] } else { &[30, 60, 200, 255] });
        }
        let seed = seed_from_pixels(&pixels).unwrap();
        assert!(seed.b() > 150 && seed.r() < 80, "{seed:?}");
        // Only greys: nothing suitable.
        let grey: Vec<u8> = std::iter::repeat_n([90u8, 90, 90, 255], 100).flatten().collect();
        assert_eq!(seed_from_pixels(&grey), None);
        assert_eq!(seed_from_pixels(&[]), None);
    }

    #[test]
    fn roles_are_named_and_complete() {
        let roles = DARK.roles();
        assert_eq!(roles.len(), 48);
        assert_eq!(roles[0].0, "primary");
        assert_eq!(roles[47].0, "on_tertiary_fixed_variant");
    }
}
