//! The fixed dark Psytify scheme: the canonical identity ([`super::palette`]) expressed as every Material 3
//! colour role, so the frontends (which read [`crate::m3::Scheme`]) can show the Constitution without a
//! second colour model. It is the scheme of the default accent «Psytify» (see [`crate::m3::accent`]).
//!
//! Canonical tokens are used verbatim where a role is one of them; the remaining roles are neutral steps
//! between them, warm only in the accent family. Contrast of every `on_*` pair is pinned by the tests.

use super::palette;
use crate::m3::Scheme;
use crate::tokens::color::Rgba;

const fn hex(rgb: u32) -> Rgba {
    Rgba::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The Psytify dark scheme.
pub const SCHEME: Scheme = Scheme {
    primary: palette::ACCENT_WARM,
    on_primary: palette::BACKGROUND,
    primary_container: hex(0x4A281B),
    on_primary_container: palette::TEXT_PRIMARY,
    inverse_primary: hex(0xA33F16),
    secondary: palette::TEXT_SECONDARY,
    on_secondary: palette::BACKGROUND,
    secondary_container: palette::SURFACE_ELEVATED,
    on_secondary_container: palette::TEXT_PRIMARY,
    tertiary: hex(0xBEBEBE),
    on_tertiary: palette::BACKGROUND,
    tertiary_container: palette::BORDER,
    on_tertiary_container: palette::TEXT_PRIMARY,
    background: palette::BACKGROUND,
    on_background: palette::TEXT_PRIMARY,
    surface: palette::SURFACE,
    on_surface: palette::TEXT_PRIMARY,
    surface_variant: palette::SURFACE_ELEVATED,
    on_surface_variant: palette::TEXT_SECONDARY,
    surface_tint: palette::ACCENT_WARM,
    inverse_surface: palette::TEXT_PRIMARY,
    inverse_on_surface: palette::BACKGROUND,
    // Rose, not red: it must not read as the accent (D-049).
    error: hex(0xF2789A),
    on_error: palette::BACKGROUND,
    error_container: hex(0x4C1B2A),
    on_error_container: hex(0xFFCEDA),
    outline: palette::TEXT_SECONDARY,
    outline_variant: palette::BORDER,
    scrim: hex(0x000000),
    surface_bright: palette::BORDER,
    surface_dim: palette::BACKGROUND,
    surface_container_lowest: hex(0x070708),
    surface_container_low: hex(0x101012),
    surface_container: palette::SURFACE,
    surface_container_high: hex(0x1D1D20),
    surface_container_highest: palette::SURFACE_ELEVATED,
    primary_fixed: hex(0xFFD3C2),
    primary_fixed_dim: palette::ACCENT_WARM,
    on_primary_fixed: palette::BACKGROUND,
    on_primary_fixed_variant: hex(0x5C2612),
    secondary_fixed: hex(0xBEBEBE),
    secondary_fixed_dim: palette::TEXT_SECONDARY,
    on_secondary_fixed: palette::BACKGROUND,
    on_secondary_fixed_variant: palette::SURFACE_ELEVATED,
    tertiary_fixed: palette::TEXT_PRIMARY,
    tertiary_fixed_dim: hex(0xBEBEBE),
    on_tertiary_fixed: palette::BACKGROUND,
    on_tertiary_fixed_variant: palette::BORDER,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::{AA_TEXT, contrast_ratio};

    #[test]
    fn every_on_role_reads_on_its_own_role() {
        let s = SCHEME;
        let pairs = [
            ("primary", s.on_primary, s.primary),
            ("primary_container", s.on_primary_container, s.primary_container),
            ("secondary", s.on_secondary, s.secondary),
            ("secondary_container", s.on_secondary_container, s.secondary_container),
            ("tertiary", s.on_tertiary, s.tertiary),
            ("tertiary_container", s.on_tertiary_container, s.tertiary_container),
            ("background", s.on_background, s.background),
            ("surface", s.on_surface, s.surface),
            ("surface_variant", s.on_surface_variant, s.surface_variant),
            ("inverse_surface", s.inverse_on_surface, s.inverse_surface),
            ("error", s.on_error, s.error),
            ("error_container", s.on_error_container, s.error_container),
            ("primary_fixed", s.on_primary_fixed, s.primary_fixed),
            ("primary_fixed_dim", s.on_primary_fixed, s.primary_fixed_dim),
            ("primary_fixed (variant)", s.on_primary_fixed_variant, s.primary_fixed),
            ("secondary_fixed", s.on_secondary_fixed, s.secondary_fixed),
            ("secondary_fixed_dim", s.on_secondary_fixed, s.secondary_fixed_dim),
            ("secondary_fixed (variant)", s.on_secondary_fixed_variant, s.secondary_fixed),
            ("tertiary_fixed", s.on_tertiary_fixed, s.tertiary_fixed),
            ("tertiary_fixed_dim", s.on_tertiary_fixed, s.tertiary_fixed_dim),
            ("tertiary_fixed (variant)", s.on_tertiary_fixed_variant, s.tertiary_fixed),
        ];
        for (role, on, ground) in pairs {
            let ratio = contrast_ratio(on, ground);
            assert!(ratio >= AA_TEXT, "on {role}: {ratio:.2}");
        }
    }

    #[test]
    fn secondary_text_reads_on_the_elevated_surfaces() {
        for ground in [SCHEME.surface_container_high, SCHEME.surface_container_highest] {
            assert!(contrast_ratio(SCHEME.on_surface_variant, ground) >= AA_TEXT);
        }
        assert!(contrast_ratio(SCHEME.inverse_primary, SCHEME.inverse_surface) >= AA_TEXT);
    }

    #[test]
    fn canonical_tokens_appear_verbatim() {
        assert_eq!(SCHEME.background, palette::BACKGROUND);
        assert_eq!(SCHEME.surface, palette::SURFACE);
        assert_eq!(SCHEME.surface_container_highest, palette::SURFACE_ELEVATED);
        assert_eq!(SCHEME.outline_variant, palette::BORDER);
        assert_eq!(SCHEME.primary, palette::ACCENT_WARM);
        assert_eq!(SCHEME.on_surface, palette::TEXT_PRIMARY);
        assert_eq!(SCHEME.on_surface_variant, palette::TEXT_SECONDARY);
    }

    #[test]
    fn every_role_is_opaque() {
        assert!(SCHEME.roles().iter().all(|(_, c)| c.a() == 0xFF));
    }
}
