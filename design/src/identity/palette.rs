//! The canonical colour tokens (design constitution, section 3). Black is structural, not an effect.
//! The warm accent is restrained: selection, focus and quiet emphasis, never a fill for whole areas.
//! Status colours (error, success) are independent of these and live with the status tokens.

use crate::tokens::color::Rgba;

/// The window and page ground.
pub const BACKGROUND: Rgba = Rgba::rgb(0x0B, 0x0B, 0x0C);
/// Panels and cards on the ground.
pub const SURFACE: Rgba = Rgba::rgb(0x15, 0x15, 0x17);
/// Menus, dialogs, hovered rows: one step above [`SURFACE`].
pub const SURFACE_ELEVATED: Rgba = Rgba::rgb(0x25, 0x25, 0x28);
pub const TEXT_PRIMARY: Rgba = Rgba::rgb(0xEA, 0xE9, 0xE6);
pub const TEXT_SECONDARY: Rgba = Rgba::rgb(0x92, 0x92, 0x96);
/// Hairlines and dividers. Decorative: it is not a component boundary on its own (3:1 would be too loud).
pub const BORDER: Rgba = Rgba::rgb(0x34, 0x34, 0x38);
/// The one warm accent.
pub const ACCENT_WARM: Rgba = Rgba::rgb(0xB5, 0xA0, 0x8A);

/// Every canonical token with its documented name, in the order of `docs/design/tokens.md`.
pub const ALL: [(&str, Rgba); 7] = [
    ("background", BACKGROUND),
    ("surface", SURFACE),
    ("surface-elevated", SURFACE_ELEVATED),
    ("text-primary", TEXT_PRIMARY),
    ("text-secondary", TEXT_SECONDARY),
    ("border", BORDER),
    ("accent-warm", ACCENT_WARM),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::{AA_TEXT, UI_COMPONENT, contrast_ratio, relative_luminance};

    #[test]
    fn values_match_the_constitution() {
        let rgb = |c: Rgba| u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b());
        assert_eq!(rgb(BACKGROUND), 0x0B0B0C);
        assert_eq!(rgb(SURFACE), 0x151517);
        assert_eq!(rgb(SURFACE_ELEVATED), 0x252528);
        assert_eq!(rgb(TEXT_PRIMARY), 0xEAE9E6);
        assert_eq!(rgb(TEXT_SECONDARY), 0x929296);
        assert_eq!(rgb(BORDER), 0x343438);
        assert_eq!(rgb(ACCENT_WARM), 0xB5A08A);
        assert!(ALL.iter().all(|(_, c)| c.a() == 0xFF), "canonical tokens are opaque");
    }

    #[test]
    fn surfaces_step_up_in_luminance() {
        let l = |c| relative_luminance(c);
        assert!(l(BACKGROUND) < l(SURFACE));
        assert!(l(SURFACE) < l(SURFACE_ELEVATED));
        assert!(l(SURFACE_ELEVATED) < l(BORDER));
    }

    #[test]
    fn text_is_readable_on_every_surface() {
        for ground in [BACKGROUND, SURFACE, SURFACE_ELEVATED] {
            assert!(contrast_ratio(TEXT_PRIMARY, ground) >= AA_TEXT);
            assert!(contrast_ratio(TEXT_SECONDARY, ground) >= AA_TEXT);
        }
    }

    #[test]
    fn the_accent_is_legible_as_text_and_as_a_control() {
        for ground in [BACKGROUND, SURFACE, SURFACE_ELEVATED] {
            assert!(contrast_ratio(ACCENT_WARM, ground) >= AA_TEXT);
            assert!(contrast_ratio(ACCENT_WARM, ground) >= UI_COMPONENT);
        }
    }
}
