//! `PsytifyM3.kt`: the Material 3 tokens of `psytify_design::m3` for Compose (schemes, the conversion
//! of the core's per-cover [`M3Scheme`] record, the per-role colour animation, type, shapes, spacing,
//! motion). Generated like `PsytifyTokens.kt`: the app never copies a value by hand.

use std::fmt::Write;

use psytify_design::m3::{self, Scheme, color, elevation, motion, shape, space, type_};
use psytify_design::tokens::color::Rgba;

/// Where the generated file lives, from the repository root.
pub const M3_KT: &str = "android-app/app/src/main/java/dev/psytify/app/design/PsytifyM3.kt";

/// `primary_container` -> `primaryContainer`.
pub(crate) fn camel(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper = false;
    for c in snake.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// A Compose `Color(0xAARRGGBB)` literal.
pub(crate) fn color_literal(c: Rgba) -> String {
    let [r, g, b, a] = c.bytes();
    format!("Color(0x{a:02X}{r:02X}{g:02X}{b:02X})")
}

pub(crate) fn float(value: f32) -> String {
    format!("{value:?}f")
}

fn scheme_literal(out: &mut String, name: &str, doc: &str, scheme: &Scheme) {
    let _ = writeln!(out, "    /** {doc} */\n    val {name}: ColorScheme = ColorScheme(");
    for (role, c) in scheme.roles() {
        let _ = writeln!(out, "        {} = {},", camel(role), color_literal(c));
    }
    out.push_str("    )\n");
}

const SEMANTIC: &[(&str, Rgba)] = &[
    ("FAVORITE", color::FAVORITE),
    ("LYRIC_ACTIVE", color::LYRIC_ACTIVE),
    ("SHIMMER_BACKGROUND", color::SHIMMER_BACKGROUND),
    ("SHIMMER_LINE", color::SHIMMER_LINE),
    ("SHIMMER_BACKGROUND_LIGHT", color::SHIMMER_BACKGROUND_LIGHT),
    ("SHIMMER_LINE_LIGHT", color::SHIMMER_LINE_LIGHT),
    ("OVERLAY", color::OVERLAY),
    ("OVERLAY_HEAVY", color::OVERLAY_HEAVY),
    ("DESKTOP_WINDOW_DARK", color::DESKTOP_WINDOW_DARK),
    ("DESKTOP_WINDOW_LIGHT", color::DESKTOP_WINDOW_LIGHT),
    ("DESKTOP_PANEL_DARK", color::DESKTOP_PANEL_DARK),
    ("PLAYER_BACKDROP", color::PLAYER_BACKDROP),
    ("IMMERSIVE_TITLE", color::IMMERSIVE_TITLE),
    ("IMMERSIVE_BODY", color::IMMERSIVE_BODY),
];

const FLOATS: &[(&str, f32)] = &[
    ("RIPPLE_PRESSED", color::RIPPLE_PRESSED),
    ("RIPPLE_HOVERED", color::RIPPLE_HOVERED),
    ("RIPPLE_FOCUSED", color::RIPPLE_FOCUSED),
    ("RIPPLE_DRAGGED", color::RIPPLE_DRAGGED),
    ("GLOW_DARK_FACTOR", color::GLOW_DARK_FACTOR),
    ("GLOW_LIGHT_TO_WHITE", color::GLOW_LIGHT_TO_WHITE),
    ("GLOW_ANGLE_DEG", color::GLOW_ANGLE_DEG),
];

const SHAPES: &[(&str, f32)] = &[
    ("ARTWORK", shape::ARTWORK),
    ("CARD", shape::CARD),
    ("PANEL", shape::PANEL),
    ("MENU", shape::MENU),
    ("PILL", shape::PILL),
];

const SPACE: &[(&str, f32)] = &[
    ("HOME_GUTTER", space::HOME_GUTTER),
    ("PLAYER_GUTTER", space::PLAYER_GUTTER),
    ("MINI_PLAYER_GUTTER", space::MINI_PLAYER_GUTTER),
    ("ITEM_GAP", space::ITEM_GAP),
    ("PANEL_GAP", space::PANEL_GAP),
    ("TOP_BAR_H", space::TOP_BAR_H),
    ("ROW_H", space::ROW_H),
    ("ROW_H_DESKTOP", space::ROW_H_DESKTOP),
    ("ROW_THUMB", space::ROW_THUMB),
    ("SEARCH_FIELD_H", space::SEARCH_FIELD_H),
    ("AVATAR", space::AVATAR),
    ("ACCOUNT_MENU_W", space::ACCOUNT_MENU_W),
    ("SHELF_AVATAR", space::SHELF_AVATAR),
    ("SHELF_COVER", space::SHELF_COVER),
    ("SHELF_COVER_LARGE", space::SHELF_COVER_LARGE),
    ("VIDEO_CARD_W", space::VIDEO_CARD_W),
    ("MOOD_TILE_W", space::MOOD_TILE_W),
    ("DETAIL_COVER", space::DETAIL_COVER),
    ("QUICK_PICKS_H", space::QUICK_PICKS_H),
    ("QUICK_PICKS_H_DESKTOP", space::QUICK_PICKS_H_DESKTOP),
    ("GRID_ITEM_MAX", space::GRID_ITEM_MAX),
    ("GLOW_H", space::GLOW_H),
    ("GLOW_SCRIM_H", space::GLOW_SCRIM_H),
    ("MINI_PLAYER_H", space::MINI_PLAYER_H),
    ("MINI_PLAYER_SLOT_H", space::MINI_PLAYER_SLOT_H),
    ("CAPSULE_H", space::CAPSULE_H),
    ("CAPSULE_BOTTOM", space::CAPSULE_BOTTOM),
    ("CAPSULE_COVER", space::CAPSULE_COVER),
    ("CONTENT_BOTTOM_PAD", space::CONTENT_BOTTOM_PAD),
    ("PLAY_BUTTON", space::PLAY_BUTTON),
    ("COMPACT_MAX_W", space::COMPACT_MAX_W),
    ("SIDEBAR_W", space::SIDEBAR_W),
    ("SIDEBAR_COLLAPSED_W", space::SIDEBAR_COLLAPSED_W),
    ("NAV_ITEM_H", space::NAV_ITEM_H),
    ("SIDEBAR_BUTTON", space::SIDEBAR_BUTTON),
    ("SIDEBAR_ROW_COVER", space::SIDEBAR_ROW_COVER),
    ("RAIL_W", space::RAIL_W),
    ("ELEVATION_1", elevation::LEVEL1),
    ("ELEVATION_2", elevation::LEVEL2),
    ("ELEVATION_3", elevation::LEVEL3),
    ("ELEVATION_4", elevation::LEVEL4),
    ("ELEVATION_5", elevation::LEVEL5),
];

const DURATIONS: &[(&str, u32)] = &[
    ("COLOR_FADE", motion::COLOR_FADE_MS),
    ("SEED_GLIDE", motion::SEED_GLIDE_MS),
    ("NAV", motion::NAV_MS),
    ("REVEAL", motion::REVEAL_MS),
    ("SHORT", motion::SHORT_MS),
    ("LYRICS_ENTER", motion::LYRICS_ENTER_MS),
    ("LYRICS_EXIT", motion::LYRICS_EXIT_MS),
    ("CONTROLS_IN", motion::CONTROLS_IN_MS),
    ("CONTROLS_OUT", motion::CONTROLS_OUT_MS),
    ("MARQUEE", motion::MARQUEE_MS),
    ("RAINBOW_CYCLE", motion::RAINBOW_CYCLE_MS),
];

const EASINGS: &[(&str, motion::Easing)] = &[
    ("FAST_OUT_SLOW_IN", motion::FAST_OUT_SLOW_IN),
    ("LINEAR_OUT_SLOW_IN", motion::LINEAR_OUT_SLOW_IN),
    ("FAST_OUT_LINEAR_IN", motion::FAST_OUT_LINEAR_IN),
    ("LINEAR", motion::LINEAR),
];

fn text_style(role: &type_::TextRole, color: &str) -> String {
    let family = match role.family {
        type_::Family::Geist => "PsytifyM3Fonts.geist",
        type_::Family::GeistMono => "PsytifyM3Fonts.geistMono",
    };
    // No line height: like the reference design, Compose takes the font's own (`line_height` is for GPUI).
    format!(
        "TextStyle(fontSize = {}.sp, fontWeight = FontWeight({}), fontFamily = {family}, color = {color})",
        float(role.size),
        role.weight
    )
}

/// The Kotlin source of `PsytifyM3.kt`.
pub fn kotlin_m3() -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated from psytify-design (design/src/m3) by `cargo run -p psytify-mobile-gen --bin kotlin-tokens`.\n\
         // Do not edit: change the Rust tokens and run the generator again.\n\
         package dev.psytify.app.design\n\n\
         import androidx.compose.animation.animateColorAsState\n\
         import androidx.compose.animation.core.AnimationSpec\n\
         import androidx.compose.animation.core.CubicBezierEasing\n\
         import androidx.compose.material3.ColorScheme\n\
         import androidx.compose.material3.Typography\n\
         import androidx.compose.runtime.Composable\n\
         import androidx.compose.ui.graphics.Color\n\
         import androidx.compose.ui.text.TextStyle\n\
         import androidx.compose.ui.text.font.Font\n\
         import androidx.compose.ui.text.font.FontFamily\n\
         import androidx.compose.ui.text.font.FontWeight\n\
         import androidx.compose.ui.unit.Dp\n\
         import androidx.compose.ui.unit.sp\n\
         import dev.psytify.app.R\n\
         import dev.psytify.app.rust.M3Scheme\n\n",
    );

    out.push_str("/** The static Material 3 schemes (seed and TonalSpot as the reference design's `AppTheme`). */\nobject PsytifySchemes {\n");
    let _ = writeln!(out, "    val SEED = {}", color_literal(m3::SEED));
    scheme_literal(&mut out, "DARK", "Dark theme (the default).", &m3::DARK);
    scheme_literal(&mut out, "LIGHT", "Light theme, neutral grey surfaces.", &m3::LIGHT);
    scheme_literal(&mut out, "AMOLED", "Dark with a black page.", &m3::AMOLED);
    out.push_str("}\n\n");

    out.push_str("/** The core's per-cover scheme (`PsytifyCore.artworkTheme`) as a Compose scheme. */\nfun M3Scheme.toColorScheme(): ColorScheme = ColorScheme(\n");
    for (role, _) in m3::DARK.roles() {
        let name = camel(role);
        let _ = writeln!(out, "    {name} = Color({name}.toInt()),");
    }
    out.push_str(")\n\n");

    out.push_str(
        "/** Every role of [target] animated with [spec] (the reference design fades palette changes over 500 ms). */\n\
         @Composable\n\
         fun animateColorScheme(target: ColorScheme, spec: AnimationSpec<Color>): ColorScheme = ColorScheme(\n",
    );
    for (role, _) in m3::DARK.roles() {
        let name = camel(role);
        let _ =
            writeln!(out, "    {name} = animateColorAsState(target.{name}, spec, label = \"{name}\").value,");
    }
    out.push_str(")\n\n");

    out.push_str("/** Colours outside the scheme, and the factors the reference design shapes artwork colours with. */\nobject PsytifyM3Colors {\n");
    for (name, c) in SEMANTIC {
        let _ = writeln!(out, "    val {name} = {}", color_literal(*c));
    }
    for (name, value) in FLOATS {
        let _ = writeln!(out, "    const val {name} = {}", float(*value));
    }
    let _ = writeln!(out, "    const val SCRIM_STEPS = {}", color::SCRIM_STEPS);
    out.push_str("}\n\n");

    out.push_str(
        "/** Geist in the three weights the roles use (700 matches SemiBold), and Geist Mono (D-012). */\n\
         object PsytifyM3Fonts {\n    \
             val geist = FontFamily(\n        \
                 Font(R.font.geist_regular, FontWeight.Normal),\n        \
                 Font(R.font.geist_medium, FontWeight.Medium),\n        \
                 Font(R.font.geist_semibold, FontWeight.SemiBold),\n    \
             )\n    \
             val geistMono = FontFamily(Font(R.font.geistmono_regular, FontWeight.Normal))\n\
         }\n\n",
    );
    out.push_str(
        "/**\n * The reference design's type scale (`Typo.kt`): titles in [title] (`onBackground`, white on immersive screens),\n \
         * the rest in [body] (`onSurfaceVariant`, `IMMERSIVE_BODY`).\n */\n\
         fun psytifyTypography(title: Color, body: Color): Typography = Typography(\n",
    );
    for (name, role) in type_::ALL.iter().filter(|(name, _)| *name != "mono") {
        let color = if role.tone == type_::Tone::Title { "title" } else { "body" };
        let _ = writeln!(out, "    {name} = {},", text_style(role, color));
    }
    out.push_str(")\n\n");
    let _ = writeln!(
        out,
        "/** Monospaced labels (Space Mono). */\nfun psytifyMono(color: Color): TextStyle = {}\n",
        text_style(&type_::MONO, "color")
    );

    out.push_str("/** Corner radii, gutters and component sizes. A pill is `RoundedCornerShape(50)`. */\nobject PsytifyM3Space {\n");
    for (name, value) in SHAPES {
        let _ = writeln!(out, "    val RADIUS_{name} = Dp({})", float(*value));
    }
    for (name, value) in SPACE {
        let _ = writeln!(out, "    val {name} = Dp({})", float(*value));
    }
    let _ = writeln!(out, "    const val NOW_PANEL_SHARE = {}", float(space::NOW_PANEL_SHARE));
    out.push_str("}\n\n");

    out.push_str("/** Durations in ms and easings. */\nobject PsytifyM3Motion {\n");
    for (name, value) in DURATIONS {
        let _ = writeln!(out, "    const val {name}_MS = {value}");
    }
    let _ = writeln!(out, "    const val LYRICS_ENTER_SCALE = {}", float(motion::LYRICS_ENTER_SCALE));
    for (name, e) in EASINGS {
        let _ = writeln!(
            out,
            "    val {name} = CubicBezierEasing({}, {}, {}, {})",
            float(e.0),
            float(e.1),
            float(e.2),
            float(e.3)
        );
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_camel_case() {
        assert_eq!(camel("on_tertiary_fixed_variant"), "onTertiaryFixedVariant");
        assert_eq!(camel("primary"), "primary");
    }

    #[test]
    fn every_role_appears_in_each_scheme_and_helper() {
        let kotlin = kotlin_m3();
        assert!(kotlin.contains("        primary = Color(0xFF8BD0EF),"));
        assert!(kotlin.contains("        background = Color(0xFFFAFAFA),"), "light neutral page");
        assert_eq!(kotlin.matches("onTertiaryFixedVariant = ").count(), 5, "3 schemes, record, animation");
        assert!(kotlin.contains("    surfaceContainerHighest = Color(surfaceContainerHighest.toInt()),"));
        assert!(kotlin.contains("    val SHIMMER_BACKGROUND = Color(0x7E343438)"));
    }

    #[test]
    fn type_follows_typo_kt() {
        let kotlin = kotlin_m3();
        assert!(kotlin.contains(
            "    titleLarge = TextStyle(fontSize = 25.0f.sp, fontWeight = FontWeight(700), fontFamily = PsytifyM3Fonts.geist, color = title),"
        ));
        assert!(
            kotlin.contains("    bodySmall = TextStyle(fontSize = 11.0f.sp, fontWeight = FontWeight(400)")
        );
        assert!(!kotlin.contains("    mono = "));
    }
}
