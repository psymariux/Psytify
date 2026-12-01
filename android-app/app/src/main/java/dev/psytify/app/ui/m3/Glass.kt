// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/expect/ui/LiquidGlass.kt (drawBackdropCustomShape:
// vibrancy, colour controls, blur and lens over a recorded backdrop, a dark scrim as the surface).
// Changes: one `glass` modifier for every floating surface, the style read from `LocalUiStyle`; a screen-space
// backdrop so sheets and dialogs, which open in windows of their own, sample the page too; below API 31 a
// translucent fill; no luminance sampling and no interactive press effect.
package dev.psytify.app.ui.m3

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.GraphicsLayerScope
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionOnScreen
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import com.kyant.backdrop.backdrops.LayerBackdrop
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.colorControls
import com.kyant.backdrop.effects.lens
import com.kyant.backdrop.effects.vibrancy
import dev.psytify.app.design.LocalUiStyle
import dev.psytify.app.rust.StyleChoice

/** Real blur and refraction need RenderEffect (API 31); lower, a translucent fill stands in. */
private val GlassSupported = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/**
 * The page the glass samples: the layer the shell records ([Modifier.glassSource]) and where that
 * layer sits on the screen, so a surface in another window finds its place in it.
 */
@Stable
class GlassSource internal constructor(internal val layer: LayerBackdrop) {
    internal var origin by mutableStateOf(Offset.Zero)
    internal val backdrop: Backdrop = ScreenBackdrop(this)
}

/** Null where no page records one (previews, the sign-in): glass surfaces then draw flat. */
val LocalGlassSource = staticCompositionLocalOf<GlassSource?> { null }

@Composable
fun rememberGlassSource(background: Color): GlassSource {
    val page by rememberUpdatedState(background)
    // One lambda for the layer's life: a new one would make a new backdrop at every recomposition.
    val record = remember<ContentDrawScope.() -> Unit> {
        {
            drawRect(page)
            drawContent()
        }
    }
    val layer = rememberLayerBackdrop(onDraw = record)
    return remember(layer) { GlassSource(layer) }
}

/** Marks the content glass samples; the glass surfaces must be drawn after it, never inside it. */
fun Modifier.glassSource(source: GlassSource): Modifier =
    this
        .layerBackdrop(source.layer)
        .onGloballyPositioned { source.origin = it.positionOnScreen() }

/** The recorded page, placed by screen position: a sheet's window is not the page's window. */
private class ScreenBackdrop(private val source: GlassSource) : Backdrop {
    override val isCoordinatesDependent: Boolean = true

    override fun DrawScope.drawBackdrop(density: Density, coordinates: LayoutCoordinates?, layerBlock: (GraphicsLayerScope.() -> Unit)?) {
        val placed = coordinates?.takeIf { it.isAttached } ?: return
        val at = placed.positionOnScreen() - source.origin
        withTransform({ translate(-at.x, -at.y) }) { drawLayer(source.layer.graphicsLayer) }
    }
}

/** How a glass surface is drawn: how much it blurs, whether it bends the light, how dark its scrim is. */
@Stable
class GlassLook(val blur: Float, val refract: Boolean, val scrim: Float) {
    companion object {
        /** Bars and the mini player: bends what passes under them. */
        val Floating = GlassLook(blur = 8f, refract = true, scrim = 0.32f)
        /** Top bars and chips: frosted, no lens (it would bend the content at a straight edge). */
        val Frosted = GlassLook(blur = 16f, refract = false, scrim = 0.38f)
        /** Sheets and dialogs. */
        val Sheet = GlassLook(blur = 24f, refract = false, scrim = 0.55f)
    }
}

/**
 * The surface of a floating element. Liquid Glass: the page behind it blurred and refracted with a thin
 * highlight and a dark scrim; below API 31, a translucent fill. Other styles: [flat], as the element
 * always was.
 */
@Composable
fun Modifier.glass(shape: Shape, flat: Color, look: GlassLook = GlassLook.Floating): Modifier {
    val source = LocalGlassSource.current
    if (LocalUiStyle.current != StyleChoice.LIQUID_GLASS || source == null) return this.background(flat, shape)
    if (!GlassSupported) return this.background(flat.copy(alpha = 0.78f), shape)
    val scrim = MaterialTheme.colorScheme.surface.copy(alpha = look.scrim)
    return this.drawBackdrop(
        backdrop = source.backdrop,
        shape = { shape },
        effects = {
            vibrancy()
            colorControls(brightness = 0.04f, contrast = 1f, saturation = 1.4f)
            blur(look.blur.dp.toPx())
            if (look.refract) lens(refractionHeight = 14.dp.toPx(), refractionAmount = size.minDimension / 2f, depthEffect = true)
        },
        onDrawSurface = { drawRect(scrim) },
    )
}

/** True when the surface is drawn as glass, for the few places that change their content with it. */
@Composable
fun isGlass(): Boolean = LocalUiStyle.current == StyleChoice.LIQUID_GLASS && LocalGlassSource.current != null

/** The corner of a dialog (Material's own 28 dp), drawn as glass or flat. */
val DialogShape = androidx.compose.foundation.shape.RoundedCornerShape(28.dp)

/** An [androidx.compose.material3.AlertDialog]'s surface in the chosen style (pass [dialogContainer] as its colour). */
@Composable
fun Modifier.glassDialog(): Modifier =
    if (isGlass()) glass(DialogShape, MaterialTheme.colorScheme.surfaceContainerHigh, GlassLook.Sheet) else this

/** Transparent where the glass draws the surface, Material's colour otherwise. */
@Composable
fun dialogContainer(): Color =
    if (isGlass()) Color.Transparent else androidx.compose.material3.AlertDialogDefaults.containerColor

/**
 * For a page whose own header floats over its list: the list records a layer of its own and the header
 * samples that, never the shell's (the header is drawn inside the shell's layer, and a layer cannot draw itself).
 * Null unless the style is Liquid Glass.
 */
@Composable
fun rememberPageGlass(): GlassSource? {
    val shell = LocalGlassSource.current
    val own = rememberGlassSource(MaterialTheme.colorScheme.background)
    return own.takeIf { shell != null }
}

fun Modifier.pageSource(page: GlassSource?): Modifier = if (page != null) glassSource(page) else this

/** The header's content: glass surfaces in it sample [page]. */
@Composable
fun OverPage(page: GlassSource?, content: @Composable () -> Unit) {
    if (page == null) content() else androidx.compose.runtime.CompositionLocalProvider(LocalGlassSource provides page, content = content)
}
