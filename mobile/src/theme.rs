//! The per-cover theme for the Kotlin app ([`ArtworkTheme`]): the core computes it once per cover
//! (`Core::artwork_theme`, cached), the app animates its scheme in over 500 ms (`Theme.kt`). Colours
//! are `0xAARRGGBB`, ready for Compose's `Color(Int)`.

use psytify_core::artwork::ArtworkTheme as CoreTheme;
use psytify_design::contrast::contrast_ratio;
use psytify_design::identity::palette::{TEXT_PRIMARY, TEXT_SECONDARY};
use psytify_design::m3::Scheme;
use psytify_design::tokens::color::Rgba;

use crate::media::Cover;

/// `0xAARRGGBB` of a colour.
pub(crate) fn argb(color: Rgba) -> u32 {
    (u32::from(color.a()) << 24) | color.hex()
}

macro_rules! scheme_record {
    ($($role:ident),* $(,)?) => {
        /// Every Material 3 role of a scheme (Compose `ColorScheme` names, fixed roles included).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
        pub struct M3Scheme {
            $(pub $role: u32,)*
        }

        impl From<&Scheme> for M3Scheme {
            fn from(scheme: &Scheme) -> Self {
                Self { $($role: argb(scheme.$role),)* }
            }
        }
    };
}

psytify_design::m3_roles!(scheme_record);

/// One fixed accent colour of Settings › Aspetto › Colore.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AccentSwatch {
    pub key: String,
    pub label: String,
    pub seed: u32,
    /// The dark scheme generated from the seed (`Scheme::from_seed`, TonalSpot).
    pub dark: M3Scheme,
}

/// The fixed accents with their schemes. Built on each call: the app asks once and keeps the answer.
#[uniffi::export]
pub fn accent_swatches() -> Vec<AccentSwatch> {
    psytify_design::m3::accent::ACCENTS
        .iter()
        .map(|a| AccentSwatch {
            key: a.key.to_owned(),
            label: a.label.to_owned(),
            seed: argb(a.seed),
            dark: (&a.dark()).into(),
        })
        .collect()
}

/// The kmpalette swatches of a cover; a target the cover has no colour for is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ArtPalette {
    pub dominant: Option<u32>,
    pub light_vibrant: Option<u32>,
    pub vibrant: Option<u32>,
    pub dark_vibrant: Option<u32>,
    pub light_muted: Option<u32>,
    pub muted: Option<u32>,
    pub dark_muted: Option<u32>,
}

/// What a screen takes from a cover.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArtworkTheme {
    /// The cover's source colour (or the app seed when none suits).
    pub seed: u32,
    /// TonalSpot schemes from the seed, with the app's light-theme rules.
    pub dark: M3Scheme,
    pub light: M3Scheme,
    /// The Vibrant dark scheme (M3 Expressive player).
    pub vibrant: M3Scheme,
    pub palette: ArtPalette,
    /// The Now Playing gradient's top colour (it ends in `PsytifyM3Colors.PLAYER_BACKDROP`).
    pub player: u32,
    /// Background of immersive pages (album, playlist, artist).
    pub immersive: u32,
    /// The Home ambient glow, already shaped for the dark and the light theme; `None` without a tint.
    pub glow_dark: Option<u32>,
    pub glow_light: Option<u32>,
    /// The cover blurred and reduced (96 px at most): stretch it, never blur it again.
    pub backdrop: Cover,
}

/// Legible artwork-derived colour field and accent for the genre tiles of Search, keeping WCAG AA contrast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ArtSwatch {
    pub field: u32,
    pub bright: u32,
    pub subtitle: u32,
}

fn rgba_from_argb(argb_val: u32) -> Rgba {
    Rgba::rgb(((argb_val >> 16) & 0xFF) as u8, ((argb_val >> 8) & 0xFF) as u8, (argb_val & 0xFF) as u8)
}

fn lerp_rgb(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u8
    };
    Rgba::rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Derives an AA-legible field, bright kicker, and subtitle colour from `theme`. Pure.
///
/// Artwork colour belongs to the expanded player and, by an explicit owner decision, to the genre tiles
/// of Search («Esplora generi e mood»), the second sanctioned use: nowhere else.
#[uniffi::export]
pub fn artwork_swatch(theme: &ArtworkTheme) -> ArtSwatch {
    let raw_field = rgba_from_argb(theme.immersive);
    let mut field = Rgba::rgb(0, 0, 0);
    for step in 0..=20u8 {
        let candidate = lerp_rgb(raw_field, Rgba::rgb(0, 0, 0), f32::from(step) * 0.05);
        if contrast_ratio(TEXT_PRIMARY, candidate) >= 6.5 {
            field = candidate;
            break;
        }
    }

    let raw_bright =
        theme.palette.light_vibrant.or(theme.palette.vibrant).map(rgba_from_argb).unwrap_or(TEXT_PRIMARY);
    let mut bright = TEXT_PRIMARY;
    for step in 0..=10u8 {
        let candidate = lerp_rgb(raw_bright, Rgba::rgb(255, 255, 255), f32::from(step) * 0.08);
        if contrast_ratio(candidate, field) >= 4.5 {
            bright = candidate;
            break;
        }
    }

    let mut subtitle = TEXT_PRIMARY;
    for step in 0..=10u8 {
        let candidate = lerp_rgb(TEXT_SECONDARY, TEXT_PRIMARY, f32::from(step) * 0.10);
        if contrast_ratio(candidate, field) >= 4.5 {
            subtitle = candidate;
            break;
        }
    }

    ArtSwatch { field: argb(field), bright: argb(bright), subtitle: argb(subtitle) }
}

impl From<&CoreTheme> for ArtworkTheme {
    fn from(theme: &CoreTheme) -> Self {
        let swatch = |s: Option<psytify_core::artwork::palette::Swatch>| {
            s.map(|s| argb(Rgba::rgb(s.rgb[0], s.rgb[1], s.rgb[2])))
        };
        let p = &theme.palette;
        Self {
            seed: argb(theme.seed),
            dark: (&theme.dark).into(),
            light: (&theme.light).into(),
            vibrant: (&theme.vibrant).into(),
            palette: ArtPalette {
                dominant: swatch(p.dominant),
                light_vibrant: swatch(p.light_vibrant),
                vibrant: swatch(p.vibrant),
                dark_vibrant: swatch(p.dark_vibrant),
                light_muted: swatch(p.light_muted),
                muted: swatch(p.muted),
                dark_muted: swatch(p.dark_muted),
            },
            player: argb(theme.player),
            immersive: argb(theme.immersive),
            glow_dark: theme.glow_dark().map(argb),
            glow_light: theme.glow_light().map(argb),
            backdrop: Cover { side: theme.backdrop.side, rgba: theme.backdrop.rgba.to_vec() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_argb_and_every_role_is_carried() {
        assert_eq!(argb(Rgba::rgb(0x8B, 0xD0, 0xEF)), 0xFF8B_D0EF);
        assert_eq!(argb(Rgba([0x38, 0x37, 0x37, 0x7E])), 0x7E38_3737);
        let record = M3Scheme::from(&psytify_design::m3::DARK);
        assert_eq!(record.primary, 0xFF8B_D0EF);
        assert_eq!(record.background, 0xFF0F_1417);
        assert_eq!(
            record.on_tertiary_fixed_variant,
            argb(psytify_design::m3::DARK.on_tertiary_fixed_variant)
        );
    }

    #[test]
    fn every_accent_carries_its_own_scheme() {
        let swatches = accent_swatches();
        assert_eq!(swatches.len(), psytify_design::m3::accent::ACCENTS.len());
        assert_eq!(swatches[0].key, "psytify");
        assert_eq!(
            swatches[0].dark,
            M3Scheme::from(&psytify_design::identity::scheme::SCHEME),
            "the first is the identity scheme"
        );
        let azure = swatches.iter().find(|s| s.key == "azure");
        assert_eq!(
            azure.map(|s| s.dark),
            Some(M3Scheme::from(&psytify_design::m3::DARK)),
            "azure is the base seed scheme"
        );
        assert_ne!(swatches[1].dark.primary, swatches[0].dark.primary);
    }

    #[test]
    fn a_core_theme_becomes_the_record() {
        let mut rgba = Vec::new();
        for _ in 0..32 * 32 {
            rgba.extend_from_slice(&[200, 30, 40, 255]);
        }
        let cover = psytify_core::artwork::CoverPixels { side: 32, rgba: rgba.into(), tint: [200, 30, 40] };
        let core = psytify_core::artwork::theme_of(&cover);
        let theme = ArtworkTheme::from(&core);
        assert_eq!(theme.dark, M3Scheme::from(&core.dark));
        assert_eq!(theme.palette.dominant, Some(0xFFC8_1828));
        assert_eq!(theme.backdrop.side, 32);
        assert_eq!(theme.backdrop.rgba.len(), 32 * 32 * 4);
        assert!(theme.glow_dark.is_some() && theme.glow_light.is_some());
        let swatch = artwork_swatch(&theme);
        assert!(contrast_ratio(TEXT_PRIMARY, rgba_from_argb(swatch.field)) >= 6.5);
        assert!(contrast_ratio(rgba_from_argb(swatch.bright), rgba_from_argb(swatch.field)) >= 4.5);
        assert!(contrast_ratio(rgba_from_argb(swatch.subtitle), rgba_from_argb(swatch.field)) >= 4.5);
    }
}
