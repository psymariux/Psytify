package dev.psytify.app.design

import androidx.compose.runtime.compositionLocalOf

/**
 * «Riduci il movimento» as the core decided it (`reduceMotion`): marquees stay still, screens and
 * panels fade instead of sliding, artwork appears without its crossfade.
 */
val LocalReduceMotion = compositionLocalOf { false }
