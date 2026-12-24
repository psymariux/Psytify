//! The colours of a cover, from the core's `ArtworkTheme` (computed off the UI thread and cached by the core). Who
//! follows one is [`super::swatches::Swatches`].

use psytify_core::artwork::ArtworkTheme;
use psytify_design::m3;
use psytify_design::tokens::color::Rgba;

use crate::theme::md;

/// The colours a screen takes from its cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint {
    /// The Spotify-style player gradient's top (ends in `PLAYER_BACKDROP`).
    pub player: Rgba,
    /// Detail-page header colour.
    pub immersive: Rgba,
    /// The Home ambient glow (dark theme shaping applied).
    pub glow: Rgba,
    /// The cover scheme's primary (dark), for accents on immersive screens.
    pub primary: Rgba,
    /// The cover's bright colour (light vibrant, else vibrant, else the glow): the seek wave's start (D-017).
    pub light: Rgba,
}

impl Tint {
    /// Before any cover: the reference design's grey fallbacks.
    pub fn neutral() -> Self {
        let scheme = md::scheme();
        Self {
            player: scheme.surface_container_highest,
            immersive: m3::color::PLAYER_BACKDROP,
            glow: scheme.surface_container,
            primary: scheme.primary,
            light: scheme.surface_container_highest,
        }
    }

    /// The accent's colours: the same everywhere, whatever plays (computed from the cached scheme).
    pub fn accent() -> Self {
        let scheme = md::scheme();
        Self {
            player: md::lerp(scheme.primary_container, scheme.primary, 0.4),
            immersive: scheme.primary_container,
            glow: scheme.primary_container,
            primary: scheme.primary,
            light: scheme.primary,
        }
    }

    pub(crate) fn of(theme: &ArtworkTheme) -> Self {
        let swatch = |swatch: Option<&psytify_core::artwork::palette::Swatch>| {
            swatch.map(|swatch| Rgba::rgb(swatch.rgb[0], swatch.rgb[1], swatch.rgb[2]))
        };
        let palette = &theme.palette;
        let glow = theme.glow_dark().unwrap_or_else(|| md::scheme().surface_container);
        Self {
            player: theme.player,
            immersive: theme.immersive,
            glow,
            primary: theme.dark.primary,
            light: swatch(palette.light_vibrant.as_ref())
                .or_else(|| swatch(palette.vibrant.as_ref()))
                .or(theme.glow)
                .unwrap_or(theme.dark.primary),
        }
    }
}
