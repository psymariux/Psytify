// Generated from psytify-design (design/src/identity) by `cargo run -p psytify-mobile-gen --bin kotlin-tokens`.
// Do not edit: change the Rust tokens and run the generator again.
package dev.psytify.app.design

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp

/** The canonical colour tokens (Constitution, section 3). */
object PsytifyPalette {
    val BACKGROUND = Color(0xFF0B0B0C)
    val SURFACE = Color(0xFF151517)
    val SURFACE_ELEVATED = Color(0xFF252528)
    val TEXT_PRIMARY = Color(0xFFEAE9E6)
    val TEXT_SECONDARY = Color(0xFF929296)
    val BORDER = Color(0xFF343438)
    val ACCENT_WARM = Color(0xFFB5A08A)
}

/** The fixed dark Psytify scheme (`identity::scheme`), the default accent's: no call into the core. */
object PsytifyIdentity {
    val SCHEME: ColorScheme = ColorScheme(
        primary = Color(0xFFB5A08A),
        onPrimary = Color(0xFF0B0B0C),
        primaryContainer = Color(0xFF383430),
        onPrimaryContainer = Color(0xFFEAE9E6),
        inversePrimary = Color(0xFF64584C),
        secondary = Color(0xFF929296),
        onSecondary = Color(0xFF0B0B0C),
        secondaryContainer = Color(0xFF252528),
        onSecondaryContainer = Color(0xFFEAE9E6),
        tertiary = Color(0xFFBEBEBE),
        onTertiary = Color(0xFF0B0B0C),
        tertiaryContainer = Color(0xFF343438),
        onTertiaryContainer = Color(0xFFEAE9E6),
        background = Color(0xFF0B0B0C),
        onBackground = Color(0xFFEAE9E6),
        surface = Color(0xFF151517),
        onSurface = Color(0xFFEAE9E6),
        surfaceVariant = Color(0xFF252528),
        onSurfaceVariant = Color(0xFF929296),
        surfaceTint = Color(0xFFB5A08A),
        inverseSurface = Color(0xFFEAE9E6),
        inverseOnSurface = Color(0xFF0B0B0C),
        error = Color(0xFFD98A80),
        onError = Color(0xFF0B0B0C),
        errorContainer = Color(0xFF4A1F1B),
        onErrorContainer = Color(0xFFF5C6BF),
        outline = Color(0xFF929296),
        outlineVariant = Color(0xFF343438),
        scrim = Color(0xFF000000),
        surfaceBright = Color(0xFF343438),
        surfaceDim = Color(0xFF0B0B0C),
        surfaceContainer = Color(0xFF151517),
        surfaceContainerHigh = Color(0xFF1D1D20),
        surfaceContainerHighest = Color(0xFF252528),
        surfaceContainerLow = Color(0xFF101012),
        surfaceContainerLowest = Color(0xFF070708),
        primaryFixed = Color(0xFFD0C4B8),
        primaryFixedDim = Color(0xFFB5A08A),
        onPrimaryFixed = Color(0xFF0B0B0C),
        onPrimaryFixedVariant = Color(0xFF302C28),
        secondaryFixed = Color(0xFFBEBEBE),
        secondaryFixedDim = Color(0xFF929296),
        onSecondaryFixed = Color(0xFF0B0B0C),
        onSecondaryFixedVariant = Color(0xFF252528),
        tertiaryFixed = Color(0xFFEAE9E6),
        tertiaryFixedDim = Color(0xFFBEBEBE),
        onTertiaryFixed = Color(0xFF0B0B0C),
        onTertiaryFixedVariant = Color(0xFF343438),
    )
}

/**
 * Corner radii in dp (D-013, D-017): `SOFT` small art in lists, `TILE` artwork tiles, `HERO` the big covers,
 * `PILL` buttons and the capsule (larger than any half height). `HAIRLINE` is in device pixels.
 */
object PsytifyShape {
    val NONE = Dp(0.0f)
    val XS = Dp(2.0f)
    val S = Dp(4.0f)
    val M = Dp(8.0f)
    val SOFT = Dp(10.0f)
    val TILE = Dp(16.0f)
    val HERO = Dp(20.0f)
    val PILL = Dp(1000.0f)
    const val HAIRLINE_PX = 1.0f
    val FOCUS_W = Dp(2.0f)
    val FOCUS_GAP = Dp(2.0f)
}

/** The 4 dp spacing scale, the grid gutter and the control and row sizes (D-013), in dp. */
object PsytifyLayout {
    val S1 = Dp(4.0f)
    val S2 = Dp(8.0f)
    val S3 = Dp(12.0f)
    val S4 = Dp(16.0f)
    val S5 = Dp(24.0f)
    val S6 = Dp(32.0f)
    val S7 = Dp(48.0f)
    val S8 = Dp(64.0f)
    val GRID_GUTTER = Dp(24.0f)
    val ROW = Dp(52.0f)
    val ROW_COMPACT = Dp(44.0f)
    val CONTROL = Dp(36.0f)
    val CONTROL_LARGE = Dp(44.0f)
    val ICON = Dp(18.0f)
    val ICON_SMALL = Dp(16.0f)
}

/** The semantic type roles (Constitution, section 4) with their line heights (D-013); colour is the screen's. */
object PsytifyText {
    val DISPLAY = TextStyle(fontSize = 36.0f.sp, lineHeight = 42.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist)
    val PAGE_TITLE = TextStyle(fontSize = 26.0f.sp, lineHeight = 32.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist)
    val SECTION_TITLE = TextStyle(fontSize = 18.0f.sp, lineHeight = 24.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist)
    val TRACK_TITLE = TextStyle(fontSize = 14.0f.sp, lineHeight = 20.0f.sp, fontWeight = FontWeight(500), fontFamily = PsytifyM3Fonts.geist)
    val BODY = TextStyle(fontSize = 14.0f.sp, lineHeight = 20.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geist)
    val SECONDARY_BODY = TextStyle(fontSize = 13.0f.sp, lineHeight = 18.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geist)
    val METADATA = TextStyle(fontSize = 11.0f.sp, lineHeight = 14.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geistMono)
    val NUMERIC = TextStyle(fontSize = 12.0f.sp, lineHeight = 16.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geistMono)
}

/** The timing tokens (Constitution, section 6): defaults in ms, the entrance rise and the one easing. */
object PsytifyTiming {
    const val MICRO_MS = 120
    const val HOVER_MS = 160
    const val COMPONENT_MS = 210
    const val PANEL_MS = 280
    const val PAGE_MS = 330
    const val ARTWORK_MS = 420
    val ENTER_RISE = Dp(6.0f)
    const val STAGGER_MS = 40
    val FAST_OUT_SLOW_IN = CubicBezierEasing(0.4f, 0.0f, 0.2f, 1.0f)
}

/** The opening animation's phone timeline in ms (D-025, `identity::intro::PHONE`); the desktop has its own. */
object PsytifyIntro {
    const val WORD_FROM_MS = 80
    const val WORD_TO_MS = 400
    const val GLIDE_FROM_MS = 0
    const val GLIDE_TO_MS = 380
    const val VEIL_FROM_MS = 60
    const val VEIL_TO_MS = 400
    const val HOLD_MS = 520
    const val WAIT_MS = 1400
    const val QUICK_MS = 160
    const val REDUCED_HOLD_MS = 120
    const val REDUCED_WAIT_MS = 500
    const val REDUCED_FADE_MS = 160
}
