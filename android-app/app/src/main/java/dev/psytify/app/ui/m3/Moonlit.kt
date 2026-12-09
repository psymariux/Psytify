// The Moonlit pieces of the phone (D-017, after the desktop's `components` and `md/moonlit.rs`): soft shapes,
// pill and round buttons, plain section titles, filter pills, the cover light, the thin arch with its crescent
// and the wave seek line. Colours are the theme's roles (the identity scheme) or the artwork's, never literals;
// radii, sizes and type come from the generated identity tokens (`PsytifyIdentity.kt`).
package dev.psytify.app.ui.m3

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyShape
import dev.psytify.app.design.PsytifyText
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.sin

/** The Moonlit shapes (D-017), from the identity radii. */
object MoonShapes {
    /** Small art in lists and the capsule's cover. */
    val Soft = RoundedCornerShape(PsytifyShape.SOFT)

    /** Artwork tiles: shelves, «Riprendi». */
    val Tile = RoundedCornerShape(PsytifyShape.TILE)

    /** The big covers: the Home hero, page heroes and the player stage. */
    val Hero = RoundedCornerShape(PsytifyShape.HERO)

    /** Buttons with a label, filter pills, the search field and the mini player. */
    val Pill = RoundedCornerShape(PsytifyShape.PILL)
}

/** The page's side margin on a phone: the 24 dp step of the scale. */
val PhoneGutter: Dp = PsytifyLayout.S5

/** A mono kicker or meta line (`metadata`), upper case, in the secondary text colour unless told otherwise. */
@Composable
fun MonoMeta(text: String, modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines: Int = 1) {
    Text(
        text.uppercase(),
        style = PsytifyText.METADATA,
        color = color,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

/**
 * A plain section title (`section-title`), no number and no rule; [action] («Mostra tutto») is a quiet text
 * button at the end, 48 dp tall to touch.
 */
@Composable
fun SectionTitle(title: String, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}) {
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            title,
            style = PsytifyText.SECTION_TITLE,
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        if (action != null) {
            Box(
                Modifier
                    .heightIn(min = PsytifyLayout.S7)
                    .clip(MoonShapes.Pill)
                    .clickable(onClick = onAction)
                    .padding(horizontal = PsytifyLayout.S2),
                contentAlignment = Alignment.Center,
            ) {
                Text(action, style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/**
 * The labelled button (D-017): a pill. [filled] is the primary action, filled with the primary text colour
 * (D-013: never the accent); otherwise a soft surface pill.
 */
@Composable
fun PillButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    filled: Boolean = true,
    enabled: Boolean = true,
) {
    val colors = MaterialTheme.colorScheme
    val container = if (filled) colors.onSurface else colors.surfaceContainerHigh
    val content = if (filled) colors.background else colors.onSurface
    Row(
        modifier
            .minimumInteractiveComponentSize()
            .heightIn(min = PsytifyLayout.CONTROL_LARGE)
            .clip(MoonShapes.Pill)
            .background(if (enabled) container else container.copy(alpha = 0.38f))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(start = if (icon != null) PsytifyLayout.S4 else PsytifyLayout.S5, end = PsytifyLayout.S5),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
    ) {
        if (icon != null) Icon(icon, contentDescription = null, tint = content, modifier = Modifier.size(PsytifyLayout.ICON + 2.dp))
        Text(text, style = PsytifyText.TRACK_TITLE, color = content, maxLines = 1)
    }
}

/**
 * A round icon button (D-017): a soft circle of [size] (44 dp by default, 48 dp to touch), the icon in the
 * middle. [label] is its accessible name; [state] its state («attiva»), if it has one.
 */
@Composable
fun RoundIconButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = PsytifyLayout.CONTROL_LARGE,
    tint: Color = MaterialTheme.colorScheme.onSurface,
    container: Color = MaterialTheme.colorScheme.surfaceContainerHigh,
    iconSize: Dp = PsytifyLayout.ICON + 2.dp,
    state: String? = null,
    enabled: Boolean = true,
) {
    Box(
        modifier
            .minimumInteractiveComponentSize()
            .size(size)
            .clip(CircleShape)
            .background(container)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics {
                contentDescription = label
                if (state != null) stateDescription = state
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = if (enabled) tint else tint.copy(alpha = 0.38f), modifier = Modifier.size(iconSize))
    }
}

/** A filter pill: the chosen one filled with the primary text colour, the others a soft surface. 48 dp to touch. */
@Composable
fun FilterPill(label: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Box(
        modifier
            .minimumInteractiveComponentSize()
            .height(PsytifyLayout.CONTROL)
            .clip(MoonShapes.Pill)
            .background(if (selected) colors.onSurface else colors.surfaceContainerHigh)
            .clickable(role = Role.Tab, onClick = onClick)
            .semantics { this.selected = selected }
            .padding(horizontal = PsytifyLayout.S4),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            style = PsytifyText.SECONDARY_BODY,
            color = if (selected) colors.background else colors.onSurfaceVariant,
            maxLines = 1,
        )
    }
}

/** A thin rounded line filled to [fraction] (2 dp): a tile's or the mini player's progress. */
@Composable
fun ThinProgress(
    fraction: Float,
    modifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.onSurface,
    track: Color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.14f),
) {
    Canvas(modifier.fillMaxWidth().height(2.dp)) {
        val stroke = size.height
        val y = size.height / 2
        drawLine(track, Offset(stroke / 2, y), Offset(size.width - stroke / 2, y), stroke, StrokeCap.Round)
        val end = (size.width * fraction.coerceIn(0f, 1f)).coerceAtLeast(stroke / 2)
        if (fraction > 0f) drawLine(color, Offset(stroke / 2, y), Offset(end, y), stroke, StrokeCap.Round)
    }
}

/**
 * Soft light behind the element (D-017): a pool of [color] centred on it, [spread] times its larger side,
 * fading to nothing; no edge, no fill under the content. Drawn outside the bounds, so a parent must not clip.
 */
fun Modifier.coverLight(color: Color, alpha: Float = 0.35f, spread: Float = 0.95f, offsetY: Float = 0.06f): Modifier =
    drawBehind {
        if (color.alpha == 0f || alpha <= 0f) return@drawBehind
        val radius = max(size.width, size.height) * spread
        val center = Offset(size.width / 2, size.height / 2 + size.height * offsetY)
        drawCircle(
            Brush.radialGradient(
                0f to color.copy(alpha = alpha),
                0.45f to color.copy(alpha = alpha * 0.45f),
                1f to color.copy(alpha = 0f),
                center = center,
                radius = radius,
            ),
            radius = radius,
            center = center,
        )
    }

/** A deep, soft shadow under a big cover (a dark pool below it, no hard edge). */
fun Modifier.coverShadow(color: Color): Modifier = drawBehind {
    val radius = size.width * 0.62f
    val center = Offset(size.width / 2, size.height * 0.62f)
    drawCircle(
        Brush.radialGradient(
            0f to color.copy(alpha = 0.55f),
            1f to color.copy(alpha = 0f),
            center = center,
            radius = radius,
        ),
        radius = radius,
        center = center,
    )
}

// The arch around the stage cover, as the desktop draws it (`md/moonlit.rs`): a 360 x 520 drawing in which the
// cover is the square (40, 78)-(320, 358) and the crescent sits at the point (180, 22).
private const val ARCH_W = 360f
private const val ARCH_H = 520f
private const val ARCH_COVER_X = 40f
private const val ARCH_COVER_Y = 78f
private const val ARCH_COVER = 280f

/** How far the arch drawing reaches beyond a cover of side [cover]: left, top, width, height. */
fun archFrame(cover: Dp): ArchFrame = ArchFrame(
    left = cover * (ARCH_COVER_X / ARCH_COVER),
    top = cover * (ARCH_COVER_Y / ARCH_COVER),
    width = cover * (ARCH_W / ARCH_COVER),
    height = cover * (ARCH_H / ARCH_COVER),
)

data class ArchFrame(val left: Dp, val top: Dp, val width: Dp, val height: Dp)

private fun archPath(): Path = Path().apply {
    moveTo(24f, 520f)
    lineTo(24f, 190f)
    cubicTo(24f, 110f, 96f, 52f, 180f, 22f)
    cubicTo(264f, 52f, 336f, 110f, 336f, 190f)
    lineTo(336f, 520f)
}

private fun archEchoPath(): Path = Path().apply {
    moveTo(38f, 520f)
    lineTo(38f, 196f)
    cubicTo(38f, 124f, 104f, 72f, 180f, 44f)
}

/** The crescent: a disc of radius 7.5 minus a disc of radius 6.4 shifted up and right, at the arch's point. */
private fun crescentPath(): Path {
    val outer = Path().apply { addOval(androidx.compose.ui.geometry.Rect(Offset(180f, 22f), 7.5f)) }
    val inner = Path().apply { addOval(androidx.compose.ui.geometry.Rect(Offset(183.4f, 19.4f), 6.4f)) }
    return Path().apply {
        op(outer, inner, androidx.compose.ui.graphics.PathOperation.Difference)
        fillType = PathFillType.NonZero
    }
}

/**
 * The thin pointed arch with its inner echo and the crescent at its point, fading out downwards (whole down to
 * 55 % of its height). Fill the [archFrame] of the cover with it.
 */
@Composable
fun MoonArch(line: Color, crescent: Color, modifier: Modifier = Modifier) {
    val arch = remember { archPath() }
    val echo = remember { archEchoPath() }
    val moon = remember { crescentPath() }
    Canvas(modifier) {
        val k = size.width / ARCH_W
        val fade = Brush.verticalGradient(
            0f to line,
            0.55f to line,
            1f to line.copy(alpha = 0f),
            startY = 0f,
            endY = ARCH_H,
        )
        val echoFade = Brush.verticalGradient(
            0f to line.copy(alpha = line.alpha * 0.45f),
            0.55f to line.copy(alpha = line.alpha * 0.45f),
            1f to line.copy(alpha = 0f),
            startY = 0f,
            endY = ARCH_H,
        )
        val width = 1.dp.toPx() / k
        scale(k, k, pivot = Offset.Zero) {
            drawPath(arch, fade, style = Stroke(width = width, cap = StrokeCap.Round))
            drawPath(echo, echoFade, style = Stroke(width = width, cap = StrokeCap.Round))
            drawPath(moon, crescent)
        }
    }
}

/** The wave's length and height, dp. */
private val WaveLength = 22.dp
private val WaveHeight = 3.dp

/**
 * The seek line of the stage (D-017): the played part a gentle sine wave in [color], the rest a flat faint
 * line, a round thumb at the position. The wave drifts while [moving] and stands still otherwise (paused, or
 * reduced motion). A tap or a drag seeks: [onSeek] gets the fraction when the finger lifts; [onScrub] follows it.
 */
@Composable
fun WaveSeek(
    fraction: Float,
    moving: Boolean,
    color: Color,
    label: String,
    onScrub: (Float) -> Unit,
    onSeek: (Float) -> Unit,
    modifier: Modifier = Modifier,
    rest: Color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.22f),
    thumb: Color = MaterialTheme.colorScheme.onSurface,
) {
    val phase = if (moving) {
        val transition = rememberInfiniteTransition(label = "wave")
        transition.animateFloat(
            0f,
            1f,
            infiniteRepeatable(tween(2400, easing = LinearEasing), RepeatMode.Restart),
            label = "wavePhase",
        ).value
    } else {
        0f
    }
    var dragging by remember { mutableStateOf<Float?>(null) }
    val shown = (dragging ?: fraction).coerceIn(0f, 1f)
    Canvas(
        modifier
            .fillMaxWidth()
            .height(PsytifyLayout.S7)
            .semantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(shown, 0f..1f)
                setProgress { target ->
                    onSeek(target.coerceIn(0f, 1f))
                    true
                }
            }
            .pointerInput(Unit) {
                detectTapGestures { at -> onSeek((at.x / size.width).coerceIn(0f, 1f)) }
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = { at ->
                        dragging = (at.x / size.width).coerceIn(0f, 1f)
                        dragging?.let(onScrub)
                    },
                    onDragEnd = {
                        dragging?.let(onSeek)
                        dragging = null
                    },
                    onDragCancel = { dragging = null },
                ) { change, _ ->
                    change.consume()
                    dragging = (change.position.x / size.width).coerceIn(0f, 1f)
                    dragging?.let(onScrub)
                }
            },
    ) {
        drawWave(shown, phase, color, rest, thumb)
    }
}

private fun DrawScope.drawWave(fraction: Float, phase: Float, color: Color, rest: Color, thumb: Color) {
    val y = size.height / 2
    val stroke = 2.dp.toPx()
    val radius = 6.dp.toPx()
    val x = radius + (size.width - 2 * radius) * fraction
    drawLine(rest, Offset(x, y), Offset(size.width - stroke / 2, y), stroke, StrokeCap.Round)
    if (x > radius) {
        val length = WaveLength.toPx()
        val height = WaveHeight.toPx()
        val wave = Path()
        var px = stroke / 2
        wave.moveTo(px, y + height * sin(2 * PI * (px / length - phase)).toFloat())
        while (px < x) {
            px = (px + 2f).coerceAtMost(x)
            // The wave settles into the line near the thumb, so the thumb sits on a flat part.
            val calm = ((x - px) / (length * 0.75f)).coerceIn(0f, 1f)
            wave.lineTo(px, y + calm * height * sin(2 * PI * (px / length - phase)).toFloat())
        }
        drawPath(wave, color, style = Stroke(width = stroke, cap = StrokeCap.Round))
    }
    drawCircle(thumb, radius, Offset(x, y))
}
