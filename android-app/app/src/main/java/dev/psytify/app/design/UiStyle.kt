package dev.psytify.app.design

import androidx.compose.runtime.staticCompositionLocalOf
import dev.psytify.app.rust.StyleChoice

/**
 * The interface style chosen in Settings («Stile»), provided at the root so a change applies live.
 * Material is today's flat look; AMOLED is true black without the artwork's glow. A stored «liquid-glass»
 * reads as Material (the core maps it).
 */
val LocalUiStyle = staticCompositionLocalOf { StyleChoice.MATERIAL }
