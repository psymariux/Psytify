// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/extension/UIExt.kt
// (titleMarquee, shimmer, angledGradientBackground, smoothScrimBrush, artworkScrimBrush, rgbFactor,
// GradientOffset) and ui/component/... (isScrollingUp).
// Changes: the marquee follows Psytify's reduced motion instead of a DataStore setting; shimmer colours
// from PsytifyM3Colors; only the helpers the ported screens use.
package dev.psytify.app.ui.m3

import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.MarqueeAnimationMode
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.IntSize
import dev.psytify.app.design.LocalIsDarkTheme
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyM3Colors
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.sin

/** [basicMarquee] that stands still with reduced motion on (the text is cut at its edge instead). */
fun Modifier.titleMarquee(
    iterations: Int = Int.MAX_VALUE,
    animationMode: MarqueeAnimationMode = MarqueeAnimationMode.Immediately,
    initialDelayMillis: Int = 1200,
    repeatDelayMillis: Int = 1200,
): Modifier = composed {
    if (LocalReduceMotion.current) {
        Modifier
    } else {
        Modifier.basicMarquee(
            iterations = iterations,
            animationMode = animationMode,
            repeatDelayMillis = repeatDelayMillis,
            initialDelayMillis = initialDelayMillis,
        )
    }
}

/** The loading sweep of the reference design's skeletons; still with reduced motion. */
fun Modifier.shimmer(): Modifier = composed {
    val dark = LocalIsDarkTheme.current
    val base = if (dark) PsytifyM3Colors.SHIMMER_BACKGROUND else PsytifyM3Colors.SHIMMER_BACKGROUND_LIGHT
    val line = if (dark) PsytifyM3Colors.SHIMMER_LINE else PsytifyM3Colors.SHIMMER_LINE_LIGHT
    if (LocalReduceMotion.current) return@composed Modifier.background(base)
    var size by remember { mutableStateOf(IntSize.Zero) }
    val transition = rememberInfiniteTransition(label = "Shimmer")
    val startOffsetX by transition.animateFloat(
        initialValue = -2 * size.width.toFloat(),
        targetValue = 2 * size.width.toFloat(),
        animationSpec = infiniteRepeatable(animation = tween(1000)),
        label = "Shimmer",
    )
    background(
        brush = Brush.linearGradient(
            colors = listOf(base, line, base),
            start = Offset(startOffsetX, 0f),
            end = Offset(startOffsetX + size.width.toFloat(), size.height.toFloat()),
        ),
    ).onGloballyPositioned { size = it.size }
}

/** [colors] as stops eased with smoothstep, so the ramp shows no crease. */
private fun easedColorStops(colors: List<Color>, stepsPerSegment: Int = PsytifyM3Colors.SCRIM_STEPS): Array<Pair<Float, Color>> {
    val segments = colors.size - 1
    val total = segments * stepsPerSegment
    return Array(total + 1) { i ->
        val segment = minOf(i / stepsPerSegment, segments - 1)
        val t = (i - segment * stepsPerSegment) / stepsPerSegment.toFloat()
        i / total.toFloat() to lerp(colors[segment], colors[segment + 1], t * t * (3f - 2f * t))
    }
}

/** A gradient at [degrees] that always spans the whole box (Home's ambient glow). */
fun Modifier.angledGradientBackground(colors: List<Color>, degrees: Float): Modifier = this.then(
    if (colors.size < 2) {
        Modifier
    } else {
        Modifier.drawBehind {
            val (x, y) = size
            val gamma = atan2(y, x)
            if (gamma == 0f || gamma == (PI / 2).toFloat()) return@drawBehind
            val normalised = (degrees % 360).let { if (it < 0) it + 360 else it }
            val alpha = (normalised * PI / 180).toFloat()
            val length = when (alpha) {
                in 0f..gamma, in (2 * PI - gamma).toFloat()..(2 * PI).toFloat() -> x / cos(alpha)
                in gamma..(PI - gamma).toFloat() -> y / sin(alpha)
                in (PI - gamma).toFloat()..(PI + gamma).toFloat() -> x / -cos(alpha)
                in (PI + gamma).toFloat()..(2 * PI - gamma).toFloat() -> y / -sin(alpha)
                else -> hypot(x, y)
            }
            val dx = cos(alpha) * length / 2
            val dy = sin(alpha) * length / 2
            drawRect(
                brush = Brush.linearGradient(
                    colorStops = easedColorStops(colors),
                    start = Offset(center.x - dx, center.y - dy),
                    end = Offset(center.x + dx, center.y + dy),
                ),
                size = size,
            )
        }
    },
)

/**
 * Vertical scrim from [from] to [to] without a visible edge: smoothstep easing and colours
 * interpolated here (so `color.copy(alpha = 0f)` does not drag the middle towards grey).
 */
fun smoothScrimBrush(
    from: Color,
    to: Color,
    startFraction: Float = 0f,
    endFraction: Float = 1f,
    startY: Float = 0f,
    endY: Float = Float.POSITIVE_INFINITY,
    steps: Int = PsytifyM3Colors.SCRIM_STEPS,
): Brush = Brush.verticalGradient(
    colorStops = Array(steps + 1) { i ->
        val t = i / steps.toFloat()
        val position = startFraction + (endFraction - startFraction) * t
        position to lerp(from, to, t * t * (3f - 2f * t))
    },
    startY = startY,
    endY = endY,
)

/** A bottom scrim that melts artwork into [color]. */
fun artworkScrimBrush(color: Color): Brush = smoothScrimBrush(from = color.copy(alpha = 0f), to = color)

fun Color.rgbFactor(factor: Float): Color = Color(min(red * factor, 1f), min(green * factor, 1f), min(blue * factor, 1f), alpha)

/** The Now Playing gradient's direction (the reference design's `GradientAngle.CW135`). */
data class GradientOffset(val start: Offset, val end: Offset)

val GradientCw135 = GradientOffset(start = Offset(Float.POSITIVE_INFINITY, 0f), end = Offset(0f, Float.POSITIVE_INFINITY))

/** True while the list scrolls towards its top (or rests). */
@Composable
fun LazyListState.isScrollingUp(): State<Boolean> {
    var previousIndex by remember(this) { mutableIntStateOf(firstVisibleItemIndex) }
    var previousOffset by remember(this) { mutableIntStateOf(firstVisibleItemScrollOffset) }
    return remember(this) {
        derivedStateOf {
            if (previousIndex != firstVisibleItemIndex) {
                previousIndex > firstVisibleItemIndex
            } else {
                previousOffset >= firstVisibleItemScrollOffset
            }.also {
                previousIndex = firstVisibleItemIndex
                previousOffset = firstVisibleItemScrollOffset
            }
        }
    }
}
