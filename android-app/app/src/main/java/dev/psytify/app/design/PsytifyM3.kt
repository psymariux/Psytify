// Generated from psytify-design (design/src/m3) by `cargo run -p psytify-mobile-gen --bin kotlin-tokens`.
// Do not edit: change the Rust tokens and run the generator again.
package dev.psytify.app.design

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp
import dev.psytify.app.R
import dev.psytify.app.rust.M3Scheme

/** The static Material 3 schemes (seed and TonalSpot as the reference design's `AppTheme`). */
object PsytifySchemes {
    val SEED = Color(0xFF8ECAE6)
    /** Dark theme (the default). */
    val DARK: ColorScheme = ColorScheme(
        primary = Color(0xFF8BD0EF),
        onPrimary = Color(0xFF003546),
        primaryContainer = Color(0xFF004D64),
        onPrimaryContainer = Color(0xFFBDE9FF),
        inversePrimary = Color(0xFF116682),
        secondary = Color(0xFFB4CAD6),
        onSecondary = Color(0xFF1F333C),
        secondaryContainer = Color(0xFF354A53),
        onSecondaryContainer = Color(0xFFD0E6F2),
        tertiary = Color(0xFFC6C2EA),
        onTertiary = Color(0xFF2E2D4D),
        tertiaryContainer = Color(0xFF454364),
        onTertiaryContainer = Color(0xFFE3DFFF),
        background = Color(0xFF0F1417),
        onBackground = Color(0xFFDFE3E7),
        surface = Color(0xFF0F1417),
        onSurface = Color(0xFFDFE3E7),
        surfaceVariant = Color(0xFF40484C),
        onSurfaceVariant = Color(0xFFC0C8CD),
        surfaceTint = Color(0xFF8BD0EF),
        inverseSurface = Color(0xFFDFE3E7),
        inverseOnSurface = Color(0xFF2C3134),
        error = Color(0xFFFFB4AB),
        onError = Color(0xFF690005),
        errorContainer = Color(0xFF93000A),
        onErrorContainer = Color(0xFFFFDAD6),
        outline = Color(0xFF8A9297),
        outlineVariant = Color(0xFF40484C),
        scrim = Color(0xFF000000),
        surfaceBright = Color(0xFF353A3D),
        surfaceDim = Color(0xFF0F1417),
        surfaceContainer = Color(0xFF1B2023),
        surfaceContainerHigh = Color(0xFF262B2D),
        surfaceContainerHighest = Color(0xFF303538),
        surfaceContainerLow = Color(0xFF171C1F),
        surfaceContainerLowest = Color(0xFF0A0F11),
        primaryFixed = Color(0xFFBDE9FF),
        primaryFixedDim = Color(0xFF8BD0EF),
        onPrimaryFixed = Color(0xFF001F2A),
        onPrimaryFixedVariant = Color(0xFF004D64),
        secondaryFixed = Color(0xFFD0E6F2),
        secondaryFixedDim = Color(0xFFB4CAD6),
        onSecondaryFixed = Color(0xFF081E27),
        onSecondaryFixedVariant = Color(0xFF354A53),
        tertiaryFixed = Color(0xFFE3DFFF),
        tertiaryFixedDim = Color(0xFFC6C2EA),
        onTertiaryFixed = Color(0xFF191836),
        onTertiaryFixedVariant = Color(0xFF454364),
    )
    /** Light theme, neutral grey surfaces. */
    val LIGHT: ColorScheme = ColorScheme(
        primary = Color(0xFF116682),
        onPrimary = Color(0xFFFFFFFF),
        primaryContainer = Color(0xFFBDE9FF),
        onPrimaryContainer = Color(0xFF001F2A),
        inversePrimary = Color(0xFF8BD0EF),
        secondary = Color(0xFF4D616C),
        onSecondary = Color(0xFFFFFFFF),
        secondaryContainer = Color(0xFFD0E6F2),
        onSecondaryContainer = Color(0xFF081E27),
        tertiary = Color(0xFF5D5B7D),
        onTertiary = Color(0xFFFFFFFF),
        tertiaryContainer = Color(0xFFE3DFFF),
        onTertiaryContainer = Color(0xFF191836),
        background = Color(0xFFFAFAFA),
        onBackground = Color(0xFF1B1B1B),
        surface = Color(0xFFFAFAFA),
        onSurface = Color(0xFF1B1B1B),
        surfaceVariant = Color(0xFFE2E2E2),
        onSurfaceVariant = Color(0xFF474747),
        surfaceTint = Color(0xFF116682),
        inverseSurface = Color(0xFF303030),
        inverseOnSurface = Color(0xFFF1F1F1),
        error = Color(0xFFBA1A1A),
        onError = Color(0xFFFFFFFF),
        errorContainer = Color(0xFFFFDAD6),
        onErrorContainer = Color(0xFF410002),
        outline = Color(0xFF777777),
        outlineVariant = Color(0xFFC7C7C7),
        scrim = Color(0xFF000000),
        surfaceBright = Color(0xFFFFFFFF),
        surfaceDim = Color(0xFFDADADA),
        surfaceContainer = Color(0xFFF1F1F1),
        surfaceContainerHigh = Color(0xFFECECEC),
        surfaceContainerHighest = Color(0xFFE6E6E6),
        surfaceContainerLow = Color(0xFFF7F7F7),
        surfaceContainerLowest = Color(0xFFFFFFFF),
        primaryFixed = Color(0xFFBDE9FF),
        primaryFixedDim = Color(0xFF8BD0EF),
        onPrimaryFixed = Color(0xFF001F2A),
        onPrimaryFixedVariant = Color(0xFF004D64),
        secondaryFixed = Color(0xFFD0E6F2),
        secondaryFixedDim = Color(0xFFB4CAD6),
        onSecondaryFixed = Color(0xFF081E27),
        onSecondaryFixedVariant = Color(0xFF354A53),
        tertiaryFixed = Color(0xFFE3DFFF),
        tertiaryFixedDim = Color(0xFFC6C2EA),
        onTertiaryFixed = Color(0xFF191836),
        onTertiaryFixedVariant = Color(0xFF454364),
    )
    /** Dark with a black page. */
    val AMOLED: ColorScheme = ColorScheme(
        primary = Color(0xFF8BD0EF),
        onPrimary = Color(0xFF003546),
        primaryContainer = Color(0xFF004D64),
        onPrimaryContainer = Color(0xFFBDE9FF),
        inversePrimary = Color(0xFF116682),
        secondary = Color(0xFFB4CAD6),
        onSecondary = Color(0xFF1F333C),
        secondaryContainer = Color(0xFF354A53),
        onSecondaryContainer = Color(0xFFD0E6F2),
        tertiary = Color(0xFFC6C2EA),
        onTertiary = Color(0xFF2E2D4D),
        tertiaryContainer = Color(0xFF454364),
        onTertiaryContainer = Color(0xFFE3DFFF),
        background = Color(0xFF000000),
        onBackground = Color(0xFFFFFFFF),
        surface = Color(0xFF000000),
        onSurface = Color(0xFFFFFFFF),
        surfaceVariant = Color(0xFF40484C),
        onSurfaceVariant = Color(0xFFC0C8CD),
        surfaceTint = Color(0xFF8BD0EF),
        inverseSurface = Color(0xFFDFE3E7),
        inverseOnSurface = Color(0xFF2C3134),
        error = Color(0xFFFFB4AB),
        onError = Color(0xFF690005),
        errorContainer = Color(0xFF93000A),
        onErrorContainer = Color(0xFFFFDAD6),
        outline = Color(0xFF8A9297),
        outlineVariant = Color(0xFF40484C),
        scrim = Color(0xFF000000),
        surfaceBright = Color(0xFF353A3D),
        surfaceDim = Color(0xFF0F1417),
        surfaceContainer = Color(0xFF1B2023),
        surfaceContainerHigh = Color(0xFF262B2D),
        surfaceContainerHighest = Color(0xFF303538),
        surfaceContainerLow = Color(0xFF171C1F),
        surfaceContainerLowest = Color(0xFF0A0F11),
        primaryFixed = Color(0xFFBDE9FF),
        primaryFixedDim = Color(0xFF8BD0EF),
        onPrimaryFixed = Color(0xFF001F2A),
        onPrimaryFixedVariant = Color(0xFF004D64),
        secondaryFixed = Color(0xFFD0E6F2),
        secondaryFixedDim = Color(0xFFB4CAD6),
        onSecondaryFixed = Color(0xFF081E27),
        onSecondaryFixedVariant = Color(0xFF354A53),
        tertiaryFixed = Color(0xFFE3DFFF),
        tertiaryFixedDim = Color(0xFFC6C2EA),
        onTertiaryFixed = Color(0xFF191836),
        onTertiaryFixedVariant = Color(0xFF454364),
    )
}

/** The core's per-cover scheme (`PsytifyCore.artworkTheme`) as a Compose scheme. */
fun M3Scheme.toColorScheme(): ColorScheme = ColorScheme(
    primary = Color(primary.toInt()),
    onPrimary = Color(onPrimary.toInt()),
    primaryContainer = Color(primaryContainer.toInt()),
    onPrimaryContainer = Color(onPrimaryContainer.toInt()),
    inversePrimary = Color(inversePrimary.toInt()),
    secondary = Color(secondary.toInt()),
    onSecondary = Color(onSecondary.toInt()),
    secondaryContainer = Color(secondaryContainer.toInt()),
    onSecondaryContainer = Color(onSecondaryContainer.toInt()),
    tertiary = Color(tertiary.toInt()),
    onTertiary = Color(onTertiary.toInt()),
    tertiaryContainer = Color(tertiaryContainer.toInt()),
    onTertiaryContainer = Color(onTertiaryContainer.toInt()),
    background = Color(background.toInt()),
    onBackground = Color(onBackground.toInt()),
    surface = Color(surface.toInt()),
    onSurface = Color(onSurface.toInt()),
    surfaceVariant = Color(surfaceVariant.toInt()),
    onSurfaceVariant = Color(onSurfaceVariant.toInt()),
    surfaceTint = Color(surfaceTint.toInt()),
    inverseSurface = Color(inverseSurface.toInt()),
    inverseOnSurface = Color(inverseOnSurface.toInt()),
    error = Color(error.toInt()),
    onError = Color(onError.toInt()),
    errorContainer = Color(errorContainer.toInt()),
    onErrorContainer = Color(onErrorContainer.toInt()),
    outline = Color(outline.toInt()),
    outlineVariant = Color(outlineVariant.toInt()),
    scrim = Color(scrim.toInt()),
    surfaceBright = Color(surfaceBright.toInt()),
    surfaceDim = Color(surfaceDim.toInt()),
    surfaceContainer = Color(surfaceContainer.toInt()),
    surfaceContainerHigh = Color(surfaceContainerHigh.toInt()),
    surfaceContainerHighest = Color(surfaceContainerHighest.toInt()),
    surfaceContainerLow = Color(surfaceContainerLow.toInt()),
    surfaceContainerLowest = Color(surfaceContainerLowest.toInt()),
    primaryFixed = Color(primaryFixed.toInt()),
    primaryFixedDim = Color(primaryFixedDim.toInt()),
    onPrimaryFixed = Color(onPrimaryFixed.toInt()),
    onPrimaryFixedVariant = Color(onPrimaryFixedVariant.toInt()),
    secondaryFixed = Color(secondaryFixed.toInt()),
    secondaryFixedDim = Color(secondaryFixedDim.toInt()),
    onSecondaryFixed = Color(onSecondaryFixed.toInt()),
    onSecondaryFixedVariant = Color(onSecondaryFixedVariant.toInt()),
    tertiaryFixed = Color(tertiaryFixed.toInt()),
    tertiaryFixedDim = Color(tertiaryFixedDim.toInt()),
    onTertiaryFixed = Color(onTertiaryFixed.toInt()),
    onTertiaryFixedVariant = Color(onTertiaryFixedVariant.toInt()),
)

/** Every role of [target] animated with [spec] (the reference design fades palette changes over 500 ms). */
@Composable
fun animateColorScheme(target: ColorScheme, spec: AnimationSpec<Color>): ColorScheme = ColorScheme(
    primary = animateColorAsState(target.primary, spec, label = "primary").value,
    onPrimary = animateColorAsState(target.onPrimary, spec, label = "onPrimary").value,
    primaryContainer = animateColorAsState(target.primaryContainer, spec, label = "primaryContainer").value,
    onPrimaryContainer = animateColorAsState(target.onPrimaryContainer, spec, label = "onPrimaryContainer").value,
    inversePrimary = animateColorAsState(target.inversePrimary, spec, label = "inversePrimary").value,
    secondary = animateColorAsState(target.secondary, spec, label = "secondary").value,
    onSecondary = animateColorAsState(target.onSecondary, spec, label = "onSecondary").value,
    secondaryContainer = animateColorAsState(target.secondaryContainer, spec, label = "secondaryContainer").value,
    onSecondaryContainer = animateColorAsState(target.onSecondaryContainer, spec, label = "onSecondaryContainer").value,
    tertiary = animateColorAsState(target.tertiary, spec, label = "tertiary").value,
    onTertiary = animateColorAsState(target.onTertiary, spec, label = "onTertiary").value,
    tertiaryContainer = animateColorAsState(target.tertiaryContainer, spec, label = "tertiaryContainer").value,
    onTertiaryContainer = animateColorAsState(target.onTertiaryContainer, spec, label = "onTertiaryContainer").value,
    background = animateColorAsState(target.background, spec, label = "background").value,
    onBackground = animateColorAsState(target.onBackground, spec, label = "onBackground").value,
    surface = animateColorAsState(target.surface, spec, label = "surface").value,
    onSurface = animateColorAsState(target.onSurface, spec, label = "onSurface").value,
    surfaceVariant = animateColorAsState(target.surfaceVariant, spec, label = "surfaceVariant").value,
    onSurfaceVariant = animateColorAsState(target.onSurfaceVariant, spec, label = "onSurfaceVariant").value,
    surfaceTint = animateColorAsState(target.surfaceTint, spec, label = "surfaceTint").value,
    inverseSurface = animateColorAsState(target.inverseSurface, spec, label = "inverseSurface").value,
    inverseOnSurface = animateColorAsState(target.inverseOnSurface, spec, label = "inverseOnSurface").value,
    error = animateColorAsState(target.error, spec, label = "error").value,
    onError = animateColorAsState(target.onError, spec, label = "onError").value,
    errorContainer = animateColorAsState(target.errorContainer, spec, label = "errorContainer").value,
    onErrorContainer = animateColorAsState(target.onErrorContainer, spec, label = "onErrorContainer").value,
    outline = animateColorAsState(target.outline, spec, label = "outline").value,
    outlineVariant = animateColorAsState(target.outlineVariant, spec, label = "outlineVariant").value,
    scrim = animateColorAsState(target.scrim, spec, label = "scrim").value,
    surfaceBright = animateColorAsState(target.surfaceBright, spec, label = "surfaceBright").value,
    surfaceDim = animateColorAsState(target.surfaceDim, spec, label = "surfaceDim").value,
    surfaceContainer = animateColorAsState(target.surfaceContainer, spec, label = "surfaceContainer").value,
    surfaceContainerHigh = animateColorAsState(target.surfaceContainerHigh, spec, label = "surfaceContainerHigh").value,
    surfaceContainerHighest = animateColorAsState(target.surfaceContainerHighest, spec, label = "surfaceContainerHighest").value,
    surfaceContainerLow = animateColorAsState(target.surfaceContainerLow, spec, label = "surfaceContainerLow").value,
    surfaceContainerLowest = animateColorAsState(target.surfaceContainerLowest, spec, label = "surfaceContainerLowest").value,
    primaryFixed = animateColorAsState(target.primaryFixed, spec, label = "primaryFixed").value,
    primaryFixedDim = animateColorAsState(target.primaryFixedDim, spec, label = "primaryFixedDim").value,
    onPrimaryFixed = animateColorAsState(target.onPrimaryFixed, spec, label = "onPrimaryFixed").value,
    onPrimaryFixedVariant = animateColorAsState(target.onPrimaryFixedVariant, spec, label = "onPrimaryFixedVariant").value,
    secondaryFixed = animateColorAsState(target.secondaryFixed, spec, label = "secondaryFixed").value,
    secondaryFixedDim = animateColorAsState(target.secondaryFixedDim, spec, label = "secondaryFixedDim").value,
    onSecondaryFixed = animateColorAsState(target.onSecondaryFixed, spec, label = "onSecondaryFixed").value,
    onSecondaryFixedVariant = animateColorAsState(target.onSecondaryFixedVariant, spec, label = "onSecondaryFixedVariant").value,
    tertiaryFixed = animateColorAsState(target.tertiaryFixed, spec, label = "tertiaryFixed").value,
    tertiaryFixedDim = animateColorAsState(target.tertiaryFixedDim, spec, label = "tertiaryFixedDim").value,
    onTertiaryFixed = animateColorAsState(target.onTertiaryFixed, spec, label = "onTertiaryFixed").value,
    onTertiaryFixedVariant = animateColorAsState(target.onTertiaryFixedVariant, spec, label = "onTertiaryFixedVariant").value,
)

/** Colours outside the scheme, and the factors the reference design shapes artwork colours with. */
object PsytifyM3Colors {
    val FAVORITE = Color(0xFFD96B86)
    val LYRIC_ACTIVE = Color(0xFFEAE9E6)
    val SHIMMER_BACKGROUND = Color(0x7E343438)
    val SHIMMER_LINE = Color(0xFF47474B)
    val SHIMMER_BACKGROUND_LIGHT = Color(0x7EDCD8D8)
    val SHIMMER_LINE_LIGHT = Color(0xFFCFC8C8)
    val OVERLAY = Color(0x320B0B0C)
    val OVERLAY_HEAVY = Color(0x8F0B0B0C)
    val DESKTOP_WINDOW_DARK = Color(0xFF0B0B0C)
    val DESKTOP_WINDOW_LIGHT = Color(0xFFFFFFFF)
    val DESKTOP_PANEL_DARK = Color(0xFF151517)
    val PLAYER_BACKDROP = Color(0xFF0B0B0C)
    val IMMERSIVE_TITLE = Color(0xFFEAE9E6)
    val IMMERSIVE_BODY = Color(0xFFACACAE)
    const val RIPPLE_PRESSED = 0.04f
    const val RIPPLE_HOVERED = 0.03f
    const val RIPPLE_FOCUSED = 0.04f
    const val RIPPLE_DRAGGED = 0.06f
    const val GLOW_DARK_FACTOR = 0.45f
    const val GLOW_LIGHT_TO_WHITE = 0.85f
    const val GLOW_ANGLE_DEG = 25.0f
    const val SCRIM_STEPS = 24
}

/** Geist in the three weights the roles use (700 matches SemiBold), and Geist Mono (D-012). */
object PsytifyM3Fonts {
    val geist = FontFamily(
        Font(R.font.geist_regular, FontWeight.Normal),
        Font(R.font.geist_medium, FontWeight.Medium),
        Font(R.font.geist_semibold, FontWeight.SemiBold),
    )
    val geistMono = FontFamily(Font(R.font.geistmono_regular, FontWeight.Normal))
}

/**
 * The reference design's type scale (`Typo.kt`): titles in [title] (`onBackground`, white on immersive screens),
 * the rest in [body] (`onSurfaceVariant`, `IMMERSIVE_BODY`).
 */
fun psytifyTypography(title: Color, body: Color): Typography = Typography(
    titleSmall = TextStyle(fontSize = 13.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist, color = title),
    titleMedium = TextStyle(fontSize = 18.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist, color = title),
    titleLarge = TextStyle(fontSize = 25.0f.sp, fontWeight = FontWeight(700), fontFamily = PsytifyM3Fonts.geist, color = title),
    bodySmall = TextStyle(fontSize = 11.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geist, color = body),
    bodyMedium = TextStyle(fontSize = 13.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geist, color = body),
    bodyLarge = TextStyle(fontSize = 18.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geist, color = body),
    displayLarge = TextStyle(fontSize = 20.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geist, color = body),
    headlineMedium = TextStyle(fontSize = 20.0f.sp, fontWeight = FontWeight(700), fontFamily = PsytifyM3Fonts.geist, color = body),
    headlineLarge = TextStyle(fontSize = 23.0f.sp, fontWeight = FontWeight(700), fontFamily = PsytifyM3Fonts.geist, color = body),
    labelMedium = TextStyle(fontSize = 16.0f.sp, fontWeight = FontWeight(700), fontFamily = PsytifyM3Fonts.geist, color = body),
    labelSmall = TextStyle(fontSize = 14.0f.sp, fontWeight = FontWeight(600), fontFamily = PsytifyM3Fonts.geist, color = body),
)

/** Monospaced labels (Space Mono). */
fun psytifyMono(color: Color): TextStyle = TextStyle(fontSize = 13.0f.sp, fontWeight = FontWeight(400), fontFamily = PsytifyM3Fonts.geistMono, color = color)

/** Corner radii, gutters and component sizes. A pill is `RoundedCornerShape(50)`. */
object PsytifyM3Space {
    val RADIUS_ARTWORK = Dp(4.0f)
    val RADIUS_CARD = Dp(8.0f)
    val RADIUS_PANEL = Dp(12.0f)
    val RADIUS_MENU = Dp(16.0f)
    val RADIUS_PILL = Dp(24.0f)
    val HOME_GUTTER = Dp(15.0f)
    val PLAYER_GUTTER = Dp(20.0f)
    val MINI_PLAYER_GUTTER = Dp(16.0f)
    val ITEM_GAP = Dp(8.0f)
    val PANEL_GAP = Dp(8.0f)
    val TOP_BAR_H = Dp(56.0f)
    val ROW_H = Dp(56.0f)
    val ROW_H_DESKTOP = Dp(64.0f)
    val ROW_THUMB = Dp(56.0f)
    val SEARCH_FIELD_H = Dp(56.0f)
    val AVATAR = Dp(44.0f)
    val ACCOUNT_MENU_W = Dp(280.0f)
    val SHELF_AVATAR = Dp(40.0f)
    val SHELF_COVER = Dp(160.0f)
    val SHELF_COVER_LARGE = Dp(180.0f)
    val VIDEO_CARD_W = Dp(200.0f)
    val MOOD_TILE_W = Dp(210.0f)
    val DETAIL_COVER = Dp(224.0f)
    val QUICK_PICKS_H = Dp(224.0f)
    val QUICK_PICKS_H_DESKTOP = Dp(256.0f)
    val GRID_ITEM_MAX = Dp(400.0f)
    val GLOW_H = Dp(360.0f)
    val GLOW_SCRIM_H = Dp(180.0f)
    val MINI_PLAYER_H = Dp(56.0f)
    val MINI_PLAYER_SLOT_H = Dp(60.0f)
    val CAPSULE_H = Dp(60.0f)
    val CAPSULE_BOTTOM = Dp(20.0f)
    val CAPSULE_COVER = Dp(32.0f)
    val CONTENT_BOTTOM_PAD = Dp(80.0f)
    val PLAY_BUTTON = Dp(72.0f)
    val COMPACT_MAX_W = Dp(600.0f)
    val SIDEBAR_W = Dp(280.0f)
    val SIDEBAR_COLLAPSED_W = Dp(72.0f)
    val NAV_ITEM_H = Dp(48.0f)
    val SIDEBAR_BUTTON = Dp(36.0f)
    val SIDEBAR_ROW_COVER = Dp(48.0f)
    val RAIL_W = Dp(80.0f)
    val ELEVATION_1 = Dp(1.0f)
    val ELEVATION_2 = Dp(3.0f)
    val ELEVATION_3 = Dp(6.0f)
    val ELEVATION_4 = Dp(8.0f)
    val ELEVATION_5 = Dp(12.0f)
    const val NOW_PANEL_SHARE = 0.3f
}

/** Durations in ms and easings. */
object PsytifyM3Motion {
    const val COLOR_FADE_MS = 500
    const val SEED_GLIDE_MS = 800
    const val NAV_MS = 300
    const val REVEAL_MS = 300
    const val SHORT_MS = 200
    const val LYRICS_ENTER_MS = 300
    const val LYRICS_EXIT_MS = 220
    const val CONTROLS_IN_MS = 180
    const val CONTROLS_OUT_MS = 500
    const val MARQUEE_MS = 3200
    const val RAINBOW_CYCLE_MS = 1000
    const val LYRICS_ENTER_SCALE = 0.96f
    val FAST_OUT_SLOW_IN = CubicBezierEasing(0.4f, 0.0f, 0.2f, 1.0f)
    val LINEAR_OUT_SLOW_IN = CubicBezierEasing(0.0f, 0.0f, 0.2f, 1.0f)
    val FAST_OUT_LINEAR_IN = CubicBezierEasing(0.4f, 0.0f, 1.0f, 1.0f)
    val LINEAR = CubicBezierEasing(0.0f, 0.0f, 1.0f, 1.0f)
}
