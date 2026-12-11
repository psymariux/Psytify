//! `PsytifyIdentity.kt`: the canonical identity of `psytify_design::identity` for Compose (the palette, the
//! fixed Psytify scheme, the Moonlit radii of D-017, the 4 dp spacing scale and control sizes of D-013, the
//! semantic type roles with their line heights, and the timing tokens). Generated like `PsytifyM3.kt`: the
//! app never copies a value by hand, and a screen reads a radius, a size or a role from here.

use std::fmt::Write;

use psytify_design::identity::typography::{self, Family, Role};
use psytify_design::identity::{intro, motion, palette, scheme, shape, space};

use crate::m3::{camel, color_literal, float};

/// Where the generated file lives, from the repository root.
pub const IDENTITY_KT: &str = "android-app/app/src/main/java/dev/psytify/app/design/PsytifyIdentity.kt";

/// `page-title` -> `PAGE_TITLE`.
fn constant(name: &str) -> String {
    name.replace('-', "_").to_uppercase()
}

const SHAPES: &[(&str, f32)] = &[
    ("NONE", shape::NONE),
    ("XS", shape::XS),
    ("S", shape::S),
    ("M", shape::M),
    ("SOFT", shape::SOFT),
    ("TILE", shape::TILE),
    ("HERO", shape::HERO),
    ("PILL", shape::PILL),
];

const LAYOUT: &[(&str, f32)] = &[
    ("S1", space::S1),
    ("S2", space::S2),
    ("S3", space::S3),
    ("S4", space::S4),
    ("S5", space::S5),
    ("S6", space::S6),
    ("S7", space::S7),
    ("S8", space::S8),
    ("GRID_GUTTER", space::GRID_GUTTER),
    ("ROW", space::ROW),
    ("ROW_COMPACT", space::ROW_COMPACT),
    ("CONTROL", space::CONTROL),
    ("CONTROL_LARGE", space::CONTROL_LARGE),
    ("ICON", space::ICON),
    ("ICON_SMALL", space::ICON_SMALL),
];

/// The roles a Compose screen sets text in (the Japanese fallback is a family, not a role here).
const ROLES: &[Role] = &[
    typography::DISPLAY,
    typography::PAGE_TITLE,
    typography::SECTION_TITLE,
    typography::TRACK_TITLE,
    typography::BODY,
    typography::SECONDARY_BODY,
    typography::METADATA,
    typography::NUMERIC,
];

const TIMINGS: &[motion::Timing] =
    &[motion::MICRO, motion::HOVER, motion::COMPONENT, motion::PANEL, motion::PAGE, motion::ARTWORK];

fn role_literal(role: &Role) -> String {
    let family = match role.family {
        Family::GeistMono => "PsytifyM3Fonts.geistMono",
        // Japanese glyphs fall back to the system font inside Geist text (D-012).
        Family::GeistSans | Family::NotoSansJp => "PsytifyM3Fonts.geist",
    };
    format!(
        "TextStyle(fontSize = {}.sp, lineHeight = {}.sp, fontWeight = FontWeight({}), fontFamily = {family})",
        float(role.size),
        float(role.line),
        role.weight
    )
}

/// The Kotlin source of `PsytifyIdentity.kt`.
pub fn kotlin_identity() -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated from psytify-design (design/src/identity) by `cargo run -p psytify-mobile-gen --bin kotlin-tokens`.\n\
         // Do not edit: change the Rust tokens and run the generator again.\n\
         package dev.psytify.app.design\n\n\
         import androidx.compose.animation.core.CubicBezierEasing\n\
         import androidx.compose.material3.ColorScheme\n\
         import androidx.compose.ui.graphics.Color\n\
         import androidx.compose.ui.text.TextStyle\n\
         import androidx.compose.ui.text.font.FontWeight\n\
         import androidx.compose.ui.unit.Dp\n\
         import androidx.compose.ui.unit.sp\n\n",
    );

    out.push_str("/** The canonical colour tokens (Constitution, section 3). */\nobject PsytifyPalette {\n");
    for (name, c) in palette::ALL {
        let _ = writeln!(out, "    val {} = {}", constant(name), color_literal(c));
    }
    out.push_str("}\n\n");

    out.push_str(
        "/** The fixed dark Psytify scheme (`identity::scheme`), the default accent's: no call into the core. */\n\
         object PsytifyIdentity {\n    val SCHEME: ColorScheme = ColorScheme(\n",
    );
    for (role, c) in scheme::SCHEME.roles() {
        let _ = writeln!(out, "        {} = {},", camel(role), color_literal(c));
    }
    out.push_str("    )\n}\n\n");

    out.push_str(
        "/**\n * Corner radii in dp (D-013, D-017): `SOFT` small art in lists, `TILE` artwork tiles, `HERO` the big covers,\n \
         * `PILL` buttons and the capsule (larger than any half height). `HAIRLINE` is in device pixels.\n */\n\
         object PsytifyShape {\n",
    );
    for (name, value) in SHAPES {
        let _ = writeln!(out, "    val {name} = Dp({})", float(*value));
    }
    let _ = writeln!(out, "    const val HAIRLINE_PX = {}", float(shape::HAIRLINE));
    let _ = writeln!(out, "    val FOCUS_W = Dp({})", float(shape::FOCUS_W));
    let _ = writeln!(out, "    val FOCUS_GAP = Dp({})", float(shape::FOCUS_GAP));
    out.push_str("}\n\n");

    out.push_str("/** The 4 dp spacing scale, the grid gutter and the control and row sizes (D-013), in dp. */\nobject PsytifyLayout {\n");
    for (name, value) in LAYOUT {
        let _ = writeln!(out, "    val {name} = Dp({})", float(*value));
    }
    out.push_str("}\n\n");

    out.push_str(
        "/** The semantic type roles (Constitution, section 4) with their line heights (D-013); colour is the screen's. */\n\
         object PsytifyText {\n",
    );
    for role in ROLES {
        let _ = writeln!(out, "    val {} = {}", constant(role.name), role_literal(role));
    }
    out.push_str("}\n\n");

    out.push_str("/** The timing tokens (Constitution, section 6): defaults in ms, the entrance rise and the one easing. */\nobject PsytifyTiming {\n");
    for timing in TIMINGS {
        let _ = writeln!(out, "    const val {}_MS = {}", constant(timing.name), timing.default_ms);
    }
    let _ = writeln!(out, "    val ENTER_RISE = Dp({})", float(motion::ENTER_RISE));
    let _ = writeln!(out, "    const val STAGGER_MS = {}", motion::STAGGER_MS);
    let [a, b, c, d] = motion::FAST_OUT_SLOW_IN;
    let _ = writeln!(
        out,
        "    val FAST_OUT_SLOW_IN = CubicBezierEasing({}, {}, {}, {})",
        float(a),
        float(b),
        float(c),
        float(d)
    );
    out.push_str("}\n\n");

    let phone = intro::PHONE;
    out.push_str(
        "/** The opening animation's phone timeline in ms (D-025, `identity::intro::PHONE`); the desktop has its own. */\nobject PsytifyIntro {\n",
    );
    for (name, span) in [("WORD", phone.word), ("GLIDE", phone.glide), ("VEIL", phone.veil)] {
        let _ = writeln!(out, "    const val {name}_FROM_MS = {}", span.from);
        let _ = writeln!(out, "    const val {name}_TO_MS = {}", span.to);
    }
    for (name, ms) in [
        ("HOLD_MS", phone.hold_ms),
        ("WAIT_MS", phone.wait_ms),
        ("QUICK_MS", phone.quick_ms),
        ("REDUCED_HOLD_MS", phone.reduced_hold_ms),
        ("REDUCED_WAIT_MS", phone.reduced_wait_ms),
        ("REDUCED_FADE_MS", phone.reduced_fade_ms),
    ] {
        let _ = writeln!(out, "    const val {name} = {ms}");
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_moonlit_radii_and_the_palette_are_there() {
        let kotlin = kotlin_identity();
        assert!(kotlin.contains("    val SOFT = Dp(10.0f)"));
        assert!(kotlin.contains("    val TILE = Dp(16.0f)"));
        assert!(kotlin.contains("    val HERO = Dp(20.0f)"));
        assert!(kotlin.contains("    val PILL = Dp(1000.0f)"));
        assert!(kotlin.contains("    val BACKGROUND = Color(0xFF0B0B0C)"));
        assert!(kotlin.contains("    val ACCENT_WARM = Color(0xFFB5A08A)"));
        assert!(kotlin.contains("    val SURFACE_ELEVATED = Color(0xFF252528)"));
    }

    #[test]
    fn the_phone_intro_timeline_is_there() {
        let kotlin = kotlin_identity();
        assert!(kotlin.contains("object PsytifyIntro {"));
        assert!(kotlin.contains(&format!("    const val HOLD_MS = {}", intro::PHONE.hold_ms)));
        assert!(kotlin.contains(&format!("    const val GLIDE_TO_MS = {}", intro::PHONE.glide.to)));
        assert!(!kotlin.contains("DESKTOP"), "only the phone's timeline goes to Compose");
    }

    #[test]
    fn the_scheme_is_the_identity_scheme() {
        let kotlin = kotlin_identity();
        assert!(kotlin.contains("        primary = Color(0xFFB5A08A),"));
        assert!(kotlin.contains("        background = Color(0xFF0B0B0C),"));
        assert_eq!(kotlin.matches(" = Color(").count(), 7 + scheme::SCHEME.roles().len());
    }

    #[test]
    fn roles_carry_size_line_weight_and_family() {
        let kotlin = kotlin_identity();
        assert!(kotlin.contains(
            "    val DISPLAY = TextStyle(fontSize = 36.0f.sp, lineHeight = 42.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist)"
        ));
        assert!(kotlin.contains("    val METADATA = TextStyle(fontSize = 11.0f.sp, lineHeight = 14.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geistMono)"));
        assert!(kotlin.contains("    const val COMPONENT_MS = 210"));
    }

    #[test]
    fn names_are_kotlin_constants() {
        assert_eq!(constant("page-title"), "PAGE_TITLE");
        assert_eq!(camel("surface_container_high"), "surfaceContainerHigh");
    }
}
