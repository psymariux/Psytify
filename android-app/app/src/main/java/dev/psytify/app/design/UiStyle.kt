package dev.psytify.app.design

import androidx.compose.runtime.staticCompositionLocalOf
import dev.psytify.app.rust.StyleChoice

/**
 * The interface style chosen in Settings («Stile»), provided at the root so a change applies live.
 * `MATERIAL` is shown as «Moonlit», the identity's soft black (D-017); AMOLED is true black. A stored
 * «liquid-glass» reads as Moonlit (the core maps it).
 */
val LocalUiStyle = staticCompositionLocalOf { StyleChoice.MATERIAL }
