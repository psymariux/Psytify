// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/theme/Theme.kt and
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/extension/UIExt.kt (rememberPaletteColor).
// Changes: the schemes come from psytify-design (PsytifyM3.kt) and the per-track scheme from the Rust
// core (`PsytifyCore.artworkTheme`) instead of MaterialKolor and kmpalette; no wallpaper colour.
package dev.psytify.app.design

import androidx.compose.animation.core.tween
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.ripple.RippleAlpha
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RippleConfiguration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import android.os.Build
import androidx.compose.material3.dynamicDarkColorScheme
import dev.psytify.app.rust.AccentSwatch
import dev.psytify.app.rust.accentSwatches
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.ArtworkTheme

/** The reference design's theme modes; AMOLED is dark with a black page. */
enum class ThemeMode { DARK, LIGHT, SYSTEM, AMOLED }

/**
 * The corner a cover takes unless its place asks for more: `SOFT` (D-017) for list art; tiles take `TILE`,
 * the hero and stage covers `HERO` (`ui/m3/Moonlit.kt`).
 */
val ArtworkShape = RoundedCornerShape(PsytifyShape.SOFT)

/** True in the dark theme (and inside [ForceDarkContent]). */
val LocalIsDarkTheme = staticCompositionLocalOf { true }

/** True on immersive screens: titles white, body `IMMERSIVE_BODY`, whatever the app theme. */
val LocalForceDarkText = staticCompositionLocalOf { false }

/** The dark scheme immersive screens use while the app is light; null only outside [PsytifyM3Theme]. */
val LocalForcedDarkColorScheme = staticCompositionLocalOf<ColorScheme?> { null }

/**
 * The accent colour chosen in Settings («Colore»): `psytify` (the default, the fixed identity scheme),
 * `system` (Material You) or a fixed colour's key. The artwork never colours the app through it: its
 * colour belongs to the expanded player alone (D-015). Provided at the root so a change applies live.
 */
val LocalAccent = staticCompositionLocalOf { ACCENT_PSYTIFY }

const val ACCENT_PSYTIFY = "psytify"
const val ACCENT_SYSTEM = "system"

/** The fixed accents with their dark schemes, built once by the core (`accentSwatches`). */
val AccentSwatches: List<AccentSwatch> by lazy { accentSwatches() }

/** The dark scheme of the accent [key]: a fixed colour's, Material You's on Android 12+, else null (the static scheme). */
@Composable
fun accentScheme(key: String): ColorScheme? {
    val context = LocalContext.current
    return remember(key) {
        when {
            // The identity scheme is generated (PsytifyIdentity.kt): the default needs no call into the core.
            key == ACCENT_PSYTIFY -> PsytifyIdentity.SCHEME
            key == ACCENT_SYSTEM && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> dynamicDarkColorScheme(context)
            else -> AccentSwatches.firstOrNull { it.key == key }?.dark?.toColorScheme()
        }
    }
}

/** The theme of the cover the app is coloured by (null: the static seed scheme). */
val LocalArtworkTheme = staticCompositionLocalOf<ArtworkTheme?> { null }

@Composable
fun isDarkTheme(mode: ThemeMode): Boolean = when (mode) {
    ThemeMode.LIGHT -> false
    ThemeMode.SYSTEM -> isSystemInDarkTheme()
    ThemeMode.DARK, ThemeMode.AMOLED -> true
}

/**
 * The Material 3 theme. Without [artwork] it is the reference design's `AppTheme` (seed `#8ECAE6`, TonalSpot);
 * with it, the scheme seeded from that cover (`ArtworkTheme.dark` / `.light`). Any change of scheme
 * fades every role over `COLOR_FADE_MS` (500 ms), as the reference design fades its palette colours.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PsytifyM3Theme(
    mode: ThemeMode = ThemeMode.DARK,
    artwork: ArtworkTheme? = null,
    accent: ColorScheme? = null,
    content: @Composable () -> Unit,
) {
    val dark = isDarkTheme(mode)
    // Built once per cover and mode, not at every recomposition.
    val target = remember(artwork, dark, mode, accent) {
        when {
            accent != null && dark -> accent
            artwork != null && dark -> artwork.dark.toColorScheme()
            artwork != null -> artwork.light.toColorScheme()
            dark -> PsytifySchemes.DARK
            else -> PsytifySchemes.LIGHT
        }.let { if (mode == ThemeMode.AMOLED) it.amoled() else it }
    }
    val scheme = animateColorScheme(target, tween(PsytifyM3Motion.COLOR_FADE_MS))
    // Immersive screens stay dark at the light theme (see ForceDarkContent).
    val lightForcedDark = remember(artwork, accent) { accent ?: artwork?.dark?.toColorScheme() ?: PsytifySchemes.DARK }
    val forcedDark = if (dark) scheme else lightForcedDark
    MaterialTheme(colorScheme = scheme, typography = psytifyTypography(scheme.onBackground, scheme.onSurfaceVariant)) {
        CompositionLocalProvider(
            LocalRippleConfiguration provides SoftRipple,
            LocalContentColor provides scheme.onSurfaceVariant,
            LocalIsDarkTheme provides dark,
            LocalForcedDarkColorScheme provides forcedDark,
            LocalArtworkTheme provides artwork,
            content = content,
        )
    }
}

/**
 * Immersive screens (Now Playing, album, playlist, artist) draw over dark artwork and stay dark even at
 * the light theme: the dark scheme, white titles and `IMMERSIVE_BODY` text.
 */
@Composable
fun ForceDarkContent(content: @Composable () -> Unit) {
    val scheme = LocalForcedDarkColorScheme.current ?: MaterialTheme.colorScheme
    MaterialTheme(
        colorScheme = scheme,
        typography = psytifyTypography(PsytifyM3Colors.IMMERSIVE_TITLE, PsytifyM3Colors.IMMERSIVE_BODY),
    ) {
        CompositionLocalProvider(
            LocalForceDarkText provides true,
            LocalIsDarkTheme provides true,
            LocalContentColor provides scheme.onSurfaceVariant,
            content = content,
        )
    }
}

/**
 * The theme of the cover at [url], from the core (computed once there, cached), for the expanded player
 * and, by an explicit owner decision, the «Esplora generi e mood» tiles of Search (`artworkSwatch`: the tile's
 * field takes the colour of the genre's cover): the shell, the lists, the headers and Settings never take the
 * artwork's colour (D-015). The last
 * theme that resolved is held while the next one loads, so the scheme fades from it instead of jumping
 * back to the seed; null until the first one arrives or without a cover.
 */
@Composable
fun rememberArtworkTheme(url: String?): ArtworkTheme? {
    var held by remember { mutableStateOf<ArtworkTheme?>(null) }
    LaunchedEffect(url) {
        if (url == null) {
            held = null
            return@LaunchedEffect
        }
        CoreHub.core?.artworkTheme(url)?.let { held = it }
    }
    return held
}

/** `0xAARRGGBB` from the core as a Compose colour. */
fun argbColor(value: UInt): Color = Color(value.toInt())

/** MaterialKolor's AMOLED: black page, white text on it; the cards step up from black, not from blue-grey. */
fun ColorScheme.amoled(): ColorScheme = copy(
    background = Color.Black,
    onBackground = Color.White,
    surface = Color.Black,
    onSurface = Color.White,
    surfaceContainerLowest = Color.Black,
    surfaceContainerLow = Color(0xFF080808),
    surfaceContainer = Color(0xFF101010),
    surfaceContainerHigh = Color(0xFF181818),
    surfaceContainerHighest = Color(0xFF212121),
)

/** The reference design's softer ripple (`SoftRippleConfiguration`): Material's alphas read as a grey flash on black. */
@OptIn(ExperimentalMaterial3Api::class)
@Suppress("DEPRECATION")
private val SoftRipple = RippleConfiguration(
    rippleAlpha = RippleAlpha(
        draggedAlpha = PsytifyM3Colors.RIPPLE_DRAGGED,
        focusedAlpha = PsytifyM3Colors.RIPPLE_FOCUSED,
        hoveredAlpha = PsytifyM3Colors.RIPPLE_HOVERED,
        pressedAlpha = PsytifyM3Colors.RIPPLE_PRESSED,
    ),
)
