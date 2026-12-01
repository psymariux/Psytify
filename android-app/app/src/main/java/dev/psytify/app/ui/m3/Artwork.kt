// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/HolderPainter.kt (the placeholder
// that fills any frame) and the Coil `AsyncImage(crossfade = 550)` calls of the screens.
// Changes: the image comes from the Rust core (`Covers`, `PsytifyCore.artwork`) instead of Coil; the
// placeholder is drawn (a note on the surface) instead of the reference design's holder.png.
package dev.psytify.app.ui.m3

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import dev.psytify.app.core.Covers
import dev.psytify.app.design.ArtworkShape
import dev.psytify.app.design.LocalForceDarkText
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.ui.icon.MusicNote
import dev.psytify.app.ui.icon.SimpIcons

/** The reference design's crossfade on every artwork. */
private const val CROSSFADE_MS = 550

/**
 * A cover from the core, cropped into [shape] and faded in over the placeholder. [large] asks for the
 * 512 px copy (the player's artwork); the rest use the 256 px one.
 */
@Composable
fun Artwork(
    url: String?,
    modifier: Modifier = Modifier,
    shape: Shape = ArtworkShape,
    large: Boolean = false,
    contentDescription: String? = null,
    onImage: ((ImageBitmap) -> Unit)? = null,
) {
    val cached = url?.let { if (large) Covers.cachedLarge(it) ?: Covers.cached(it) else Covers.cached(it) }
    var image by remember(url, large) { mutableStateOf(cached) }
    val still = LocalReduceMotion.current
    val fade = remember(url, large) { Animatable(if (cached != null || still) 1f else 0f) }
    LaunchedEffect(url, large) {
        if (url == null) return@LaunchedEffect
        if (image == null) image = Covers.get(url)
        if (large) Covers.getLarge(url)?.let { image = it }
        if (fade.value < 1f) fade.animateTo(1f, tween(CROSSFADE_MS))
    }
    LaunchedEffect(image) { image?.let { onImage?.invoke(it) } }
    Box(modifier.clip(shape)) {
        val faded by remember(fade) { derivedStateOf { fade.value >= 1f } }
        if (image == null || !faded) Holder(Modifier.fillMaxSize())
        image?.let { shown ->
            Image(
                shown,
                contentDescription = contentDescription,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize().graphicsLayer { alpha = fade.value },
            )
        }
    }
}

/** The artwork placeholder: the surface with a note in its middle, filling whatever frame it is in. */
@Composable
fun Holder(modifier: Modifier = Modifier) {
    val forceDark = LocalForceDarkText.current
    val colors = MaterialTheme.colorScheme
    Box(
        modifier.background(if (forceDark) colors.surfaceContainerHighest else colors.surfaceContainerHigh),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            SimpIcons.MusicNote,
            contentDescription = null,
            tint = colors.onSurfaceVariant.copy(alpha = 0.5f),
            modifier = Modifier.fillMaxSize(0.4f),
        )
    }
}
