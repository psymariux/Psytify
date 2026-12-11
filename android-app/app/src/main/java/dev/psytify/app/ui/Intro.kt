package dev.psytify.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.invisibleToUser
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyIntro
import dev.psytify.app.design.PsytifyPalette
import dev.psytify.app.design.PsytifyTiming
import dev.psytify.app.ui.icon.PsytifyMark
import dev.psytify.app.ui.icon.PsytifyWord
import dev.psytify.app.ui.icon.PsytifyWordTittle
import dev.psytify.app.ui.icon.SimpIcons
import kotlin.math.pow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import androidx.compose.foundation.gestures.detectTapGestures as detectTap

/**
 * The opening animation of the phone (D-025, `identity::intro::PHONE`; the desktop has its own in `intro.rs`).
 *
 * The system splash (Android 12+, `ic_splash_kiku` on the near-black window) already shows the whole Kiku mark, so
 * the sequence starts from it with no change at all: the first frame draws the mark at the same size and place.
 *  1. **Settle**: the mark lifts a few dp as the wordmark wipes in under it, from the left.
 *  2. **Hold**: nothing moves until `HOLD_MS` and, while the core has published nothing, until it does (at most
 *     `WAIT_MS`). The core starts in parallel in `CoreHub`; nothing waits for the animation.
 *  3. **Hand-off**: the mark glides and shrinks to the top bar's own mark (the Home reports where it is, and hides
 *     its copy until the glide lands) while the wordmark fades and a veil over the screen lifts from the top, so
 *     the bar, the page and the tabs come in one after the other. The screen answers touches from the start of
 *     the hand-off; a tap or Back during the settle or the hold makes it quick (`QUICK_MS`).
 *
 * Reduced motion: the whole mark and the wordmark at once, then one short fade, no movement. It plays once per
 * process (a cold start), never when a screen is left or entered. The timeline is a pure function of the elapsed
 * time ([IntroPlan]); the drawing reads it in the draw phase only, so nothing recomposes while it runs, and a hold
 * costs no frames.
 */
object IntroState {
    /** Set when the animation starts: it does not play again until the process restarts. */
    var started = false
}

/** Where the top bar's mark is, for the animation's landing (set by the Home, read by the overlay). */
@Stable
class IntroDock {
    var bounds by mutableStateOf<Rect?>(null)

    /** The animation is still carrying the mark: the screen's own copy stays hidden until it lands. */
    var carrying by mutableStateOf(false)
}

val LocalIntroDock = compositionLocalOf { IntroDock() }

/** The mark in the Home's top bar: reports its place to the animation and stays hidden while the animation carries it. */
fun Modifier.introDock(dock: IntroDock): Modifier =
    onGloballyPositioned { dock.bounds = it.boundsInRoot() }
        .drawWithContent { if (!dock.carrying) drawContent() }

/** What the animation shows at one instant. */
enum class IntroPhase { SETTLE, HAND_OFF, FADE, DONE }

/** One instant: the phase and the ms into it (a quick hand-off reports the full timeline's ms). */
data class IntroFrame(val phase: IntroPhase, val t: Int)

/** What the frame loop does after drawing a frame. */
sealed interface IntroNext {
    /** Something moves: a frame at every vsync. */
    data object Animate : IntroNext

    /** Nothing moves for this many ms (a hold). */
    data class After(val ms: Int) : IntroNext

    data object Over : IntroNext
}

/** The circumstances that decide the timeline. A pure function of the elapsed time, like the desktop's `Plan`. */
data class IntroPlan(val reduced: Boolean, val readyMs: Int? = null, val skipMs: Int? = null) {
    private val handOffMs get() = maxOf(PsytifyIntro.GLIDE_TO_MS, PsytifyIntro.VEIL_TO_MS)
    private val drawnMs get() = PsytifyIntro.WORD_TO_MS

    /** When the hand-off (or the fade) starts. */
    val exitAt: Int
        get() {
            val hold = if (reduced) PsytifyIntro.REDUCED_HOLD_MS else PsytifyIntro.HOLD_MS
            val wait = if (reduced) PsytifyIntro.REDUCED_WAIT_MS else PsytifyIntro.WAIT_MS
            val regular = maxOf(hold, readyMs ?: wait).coerceAtMost(wait)
            return skipMs?.let { minOf(it, regular) } ?: regular
        }

    private val exitLen: Int
        get() = when {
            reduced -> PsytifyIntro.REDUCED_FADE_MS
            skipMs != null -> PsytifyIntro.QUICK_MS
            else -> handOffMs
        }

    val end: Int get() = exitAt + exitLen

    fun frameAt(elapsed: Int): IntroFrame {
        val exit = exitAt
        if (elapsed >= end) return IntroFrame(IntroPhase.DONE, 0)
        if (elapsed >= exit) {
            val t = elapsed - exit
            return if (reduced) {
                IntroFrame(IntroPhase.FADE, t)
            } else {
                // A quick hand-off plays the full timeline faster.
                IntroFrame(IntroPhase.HAND_OFF, if (skipMs != null) t * handOffMs / PsytifyIntro.QUICK_MS else t)
            }
        }
        return IntroFrame(IntroPhase.SETTLE, if (reduced) drawnMs else minOf(elapsed, drawnMs))
    }

    fun next(elapsed: Int): IntroNext = when (frameAt(elapsed).phase) {
        IntroPhase.DONE -> IntroNext.Over
        IntroPhase.HAND_OFF, IntroPhase.FADE -> IntroNext.Animate
        IntroPhase.SETTLE ->
            if (!reduced && elapsed < drawnMs) IntroNext.Animate else IntroNext.After(maxOf(exitAt - elapsed, 1))
    }
}

/** A stretch of the timeline as progress 0 to 1. */
internal fun span(t: Int, from: Int, to: Int): Float = when {
    t >= to -> 1f
    t <= from -> 0f
    else -> (t - from).toFloat() / (to - from)
}

private val EaseOut = CubicBezierEasing(0.2f, 0f, 0f, 1f)

/** The system splash's icon is the mark at this side (`ic_splash_kiku`, generated by `design/tools/launcher.py`). */
private val SplashMark = 112.dp

/** The wordmark's width under the mark, and the breath between them. */
private val WordWidth = 152.dp
private val WordGap = 14.dp

/** The word box's ratio (`WORD_VIEW` of `design/tools/icons.py`: 477 x 138). */
private const val WORD_RATIO = 477f / 138f

/** The soft edge of the wordmark's wipe, as a share of its width; and of the veil's sweep, of the height. */
private const val FEATHER = 0.32f
private const val SWEEP_FEATHER = 0.6f

/** The wordmark fades out over this many ms at the start of the hand-off. */
private const val WORD_OUT_MS = 140

/**
 * The mark in flight: its centre and side from `from` (the splash) to `to` (the top bar), `e` the eased progress.
 * The side moves geometrically, so the mark shrinks at an even pace to the eye; the centre moves linearly.
 */
internal data class Spot(val x: Float, val y: Float, val side: Float)

internal fun glide(from: Spot, to: Spot, e: Float): Spot =
    Spot(from.x + (to.x - from.x) * e, from.y + (to.y - from.y) * e, from.side * (to.side / from.side).pow(e))

/**
 * The app with the opening animation over it, once per process. [ready] is the core's first publication (nothing
 * else waits for the animation). With the animation over, only [content] remains.
 */
@Composable
fun IntroHost(ready: Boolean, content: @Composable () -> Unit) {
    val reduced = LocalReduceMotion.current
    val dock = remember { IntroDock() }
    val playing = remember {
        val first = !IntroState.started
        IntroState.started = true
        first
    }
    if (!playing) {
        content()
        return
    }
    var over by remember { mutableStateOf(false) }
    var elapsed by remember { mutableIntStateOf(0) }
    var plan by remember { mutableStateOf(IntroPlan(reduced)) }
    val startNanos = remember { longArrayOf(-1L) }
    val phase by remember { derivedStateOf { plan.frameAt(elapsed).phase } }

    LaunchedEffect(Unit) {
        dock.carrying = true
        startNanos[0] = withFrameNanos { it }
        while (true) {
            val now = withFrameNanos { it }
            elapsed = ((now - startNanos[0]) / 1_000_000L).toInt()
            val frame = plan.frameAt(elapsed)
            // The top bar's own mark shows again the frame the glide lands (the overlay's copy is the same pixels).
            if (frame.phase == IntroPhase.HAND_OFF && frame.t >= PsytifyIntro.GLIDE_TO_MS) dock.carrying = false
            when (val next = plan.next(elapsed)) {
                IntroNext.Over -> {
                    dock.carrying = false
                    over = true
                    return@LaunchedEffect
                }
                IntroNext.Animate -> Unit
                // A hold: no frames until its end, or until the core publishes or a tap cuts it short.
                is IntroNext.After -> withTimeoutOrNull(next.ms.toLong()) { snapshotFlow { plan }.drop(1).first() }
            }
        }
    }
    LaunchedEffect(ready) {
        if (ready && plan.readyMs == null) {
            // The frame loop starts in the effect above; wait for its first frame.
            val now = withFrameNanos { it }
            if (startNanos[0] >= 0 && plan.readyMs == null) {
                plan = plan.copy(readyMs = ((now - startNanos[0]) / 1_000_000L).toInt())
            }
        }
    }
    val skip = {
        if (plan.skipMs == null && phase == IntroPhase.SETTLE) plan = plan.copy(skipMs = elapsed)
    }

    CompositionLocalProvider(LocalIntroDock provides dock) {
        Box(Modifier.fillMaxSize()) {
            content()
            if (!over) {
                BackHandler(enabled = phase == IntroPhase.SETTLE) { skip() }
                IntroOverlay(phase = phase, frame = { plan.frameAt(elapsed) }, reduced = reduced, dock = dock, onSkip = skip)
            }
        }
    }
}

@Composable
private fun IntroOverlay(
    phase: IntroPhase,
    frame: () -> IntroFrame,
    reduced: Boolean,
    dock: IntroDock,
    onSkip: () -> Unit,
) {
    val density = LocalDensity.current
    val background = MaterialTheme.colorScheme.background
    val ink = MaterialTheme.colorScheme.onSurface
    val accent = PsytifyPalette.ACCENT_WARM
    // Until the hand-off the overlay takes the touches (a tap skips); in it the screen below already answers.
    val touch = if (phase == IntroPhase.SETTLE || phase == IntroPhase.FADE) {
        Modifier.pointerInput(Unit) { detectTap { onSkip() } }
    } else {
        Modifier
    }
    BoxWithConstraints(Modifier.fillMaxSize().semantics { invisibleToUser() }.then(touch)) {
        val windowW = with(density) { maxWidth.toPx() }
        val windowH = with(density) { maxHeight.toPx() }
        val markSide = with(density) { SplashMark.toPx() }
        val wordW = with(density) { WordWidth.toPx() }
        val wordH = wordW / WORD_RATIO
        val gap = with(density) { WordGap.toPx() }
        // The mark rests at the middle of the window with no wordmark (the system splash) and lifts by half of what
        // the wordmark adds under it.
        val lift = (gap + wordH) / 2f

        // How far the wordmark has settled in (0 to 1): the wipe, and the mark's lift with it.
        fun settled(f: IntroFrame): Float = when {
            reduced -> 1f
            f.phase == IntroPhase.SETTLE -> EaseOut.transform(span(f.t, PsytifyIntro.WORD_FROM_MS, PsytifyIntro.WORD_TO_MS))
            else -> 1f
        }

        // The veil: the window colour, whole while the mark settles, lifting from the top in the hand-off.
        Box(
            Modifier.fillMaxSize().drawWithContent {
                val f = frame()
                when (f.phase) {
                    IntroPhase.SETTLE -> drawRect(background)
                    IntroPhase.FADE -> drawRect(background.copy(alpha = 1f - span(f.t, 0, PsytifyIntro.REDUCED_FADE_MS)))
                    IntroPhase.HAND_OFF -> {
                        val b = EaseOut.transform(span(f.t, PsytifyIntro.VEIL_FROM_MS, PsytifyIntro.VEIL_TO_MS)) * (1f + SWEEP_FEATHER)
                        drawRect(
                            Brush.verticalGradient(
                                listOf(background.copy(alpha = 0f), background),
                                startY = size.height * (b - SWEEP_FEATHER),
                                endY = size.height * b,
                            ),
                        )
                    }
                    IntroPhase.DONE -> Unit
                }
            },
        )

        // The wordmark: wiped in from the left, rising a little, then faded away in the hand-off.
        Box(
            Modifier
                .align(Alignment.TopStart)
                .size(WordWidth, with(density) { wordH.toDp() })
                .graphicsLayer {
                    val f = frame()
                    val s = settled(f)
                    transformOrigin = TransformOrigin(0f, 0f)
                    translationX = (windowW - wordW) / 2f
                    translationY = windowH / 2f - lift + markSide / 2f + gap + (1f - s) * wordH * 0.18f
                    alpha = when (f.phase) {
                        IntroPhase.SETTLE -> s
                        IntroPhase.HAND_OFF -> 1f - PsytifyTiming.FAST_OUT_SLOW_IN.transform(span(f.t, 0, WORD_OUT_MS))
                        IntroPhase.FADE -> 1f - span(f.t, 0, PsytifyIntro.REDUCED_FADE_MS)
                        IntroPhase.DONE -> 0f
                    }
                    compositingStrategy = CompositingStrategy.Offscreen
                }
                .drawWithContent {
                    drawContent()
                    // The wipe as a mask: opaque up to its soft edge, clear after.
                    val f = frame()
                    if (f.phase == IntroPhase.SETTLE) {
                        val s = settled(f)
                        if (s < 1f) {
                            val edge = size.width * s * (1f + FEATHER)
                            drawRect(
                                Brush.horizontalGradient(
                                    listOf(Color.Black, Color.Transparent),
                                    startX = edge - size.width * FEATHER,
                                    endX = edge,
                                ),
                                blendMode = BlendMode.DstIn,
                            )
                        }
                    }
                },
        ) {
            Icon(SimpIcons.PsytifyWord, contentDescription = null, tint = ink, modifier = Modifier.fillMaxSize())
            Icon(SimpIcons.PsytifyWordTittle, contentDescription = null, tint = accent, modifier = Modifier.fillMaxSize())
        }

        // The mark: whole from the first frame, lifting, then gliding to the top bar's own.
        Icon(
            SimpIcons.PsytifyMark,
            contentDescription = null,
            tint = ink,
            modifier = Modifier
                .align(Alignment.TopStart)
                .size(SplashMark)
                .graphicsLayer {
                    val f = frame()
                    transformOrigin = TransformOrigin.Center
                    val rest = Spot(windowW / 2f, windowH / 2f - lift * settled(f), markSide)
                    var spot = rest
                    var fade = 1f
                    when (f.phase) {
                        IntroPhase.HAND_OFF -> {
                            val e = PsytifyTiming.FAST_OUT_SLOW_IN.transform(
                                span(f.t, PsytifyIntro.GLIDE_FROM_MS, PsytifyIntro.GLIDE_TO_MS),
                            )
                            val to = dock.bounds?.let { Spot(it.center.x, it.center.y, it.width) }
                            if (to != null) spot = glide(rest, to, e) else fade = 1f - e
                        }
                        IntroPhase.FADE -> fade = 1f - span(f.t, 0, PsytifyIntro.REDUCED_FADE_MS)
                        else -> Unit
                    }
                    translationX = spot.x - markSide / 2f
                    translationY = spot.y - markSide / 2f
                    scaleX = spot.side / markSide
                    scaleY = spot.side / markSide
                    alpha = fade
                },
        )
    }
}
