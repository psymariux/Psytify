package dev.psytify.app.ui.m3

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.systemGestures
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.SettingsAction
import dev.psytify.app.ui.ClipBackdrop
import dev.psytify.app.ui.clipFailed
import dev.psytify.app.ui.offersClip
import dev.psytify.app.core.Playback
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyM3Colors
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.ClipStatus
import dev.psytify.app.rust.LyricsCursor
import dev.psytify.app.rust.LyricsSnapshot
import dev.psytify.app.rust.LyricsStatus
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.ui.ClipNote
import dev.psytify.app.ui.ClipPlayer
import dev.psytify.app.ui.icon.FullscreenExit
import dev.psytify.app.ui.icon.SimpIcons
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import dev.psytify.app.core.Covers
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyType
import dev.psytify.app.rust.RepeatMode
import dev.psytify.app.ui.icon.Favorite
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.KeyboardArrowDown
import dev.psytify.app.ui.icon.Lyrics
import dev.psytify.app.ui.icon.Movie
import dev.psytify.app.ui.icon.QueueMusic
import dev.psytify.app.ui.icon.Repeat
import dev.psytify.app.ui.icon.RepeatOne
import dev.psytify.app.ui.icon.Shuffle
import dev.psytify.app.ui.icon.Speaker
import dev.psytify.app.ui.icon.ZoomIn
import dev.psytify.app.ui.icon.ZoomOut
import kotlinx.coroutines.delay

/** The video controls hide this long after the last touch. */
private const val CONTROLS_HIDE_MS = 3000L

private fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}

/**
 * The dialog's window without system bars (they come back for a moment on an edge swipe) and the
 * activity's orientation for as long as this is composed; the manifest's portrait lock returns after.
 */
@Composable
private fun Immersive(orientation: Int) {
    val view = LocalView.current
    val activity = LocalContext.current.activity()
    DisposableEffect(orientation) {
        val before = activity?.requestedOrientation ?: ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        activity?.requestedOrientation = orientation
        val window = (view.parent as? DialogWindowProvider)?.window
        val controller = window?.let {
            WindowCompat.setDecorFitsSystemWindows(it, false)
            WindowInsetsControllerCompat(it, view).also { controller ->
                controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                controller.hide(WindowInsetsCompat.Type.systemBars())
            }
        }
        onDispose {
            controller?.show(WindowInsetsCompat.Type.systemBars())
            activity?.requestedOrientation = before
        }
    }
}

private val FullProperties = DialogProperties(
    usePlatformDefaultWidth = false,
    decorFitsSystemWindows = false,
    dismissOnClickOutside = false,
)

/**
 * The lyrics on the whole screen (D-023, after the owner's reference): the cover fills the screen, darkened and
 * softened (with a music video on offer, D-027, the clip fills it instead once its first frame is there, under the
 * same scrims), and the lines are large over it with the current one bright, the past ones dimmed and the coming
 * ones fainter and softer the further they are. Portrait: a top row (close and the queue on the left, lyrics
 * on or off and the lyric size on the right), the lines, and a compact foot (title, artist, a thin seek line
 * with its times, the transport with the heart). Landscape: the reference's two columns, the top row and the
 * foot on the left, the lines on the right with their two buttons under them. The cursor is the sheet's, so
 * nothing here runs a clock of its own beyond the times.
 */
@Composable
fun FullscreenLyrics(
    playback: Playback,
    core: PsytifyCore,
    lyrics: LyricsSnapshot?,
    cursor: LyricsCursor,
    onQueue: (() -> Unit)? = null,
    onConnect: (() -> Unit)? = null,
    onDismiss: () -> Unit,
) {
    Dialog(onDismissRequest = onDismiss, properties = FullProperties) {
        Immersive(ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR)
        ForceDarkContent { FullscreenLyricsContent(playback, core, lyrics, cursor, onQueue, onConnect, onDismiss) }
    }
}

/** The backdrop's darkening (the background colour at these opacities), so the text keeps AA on a white cover. */
private const val SCRIM_LIGHT = 0.45f
private const val SCRIM_LYRICS = 0.72f
private const val SCRIM_FOOT = 0.93f

/** Where the foot scrim reaches [SCRIM_FOOT] (a fraction of the height); it holds it to the bottom. */
private const val FOOT_FULL = 0.84f

/** How grey the backdrop is drawn (1 = the cover's own colour). */
private const val BACKDROP_SATURATION = 0.35f

/**
 * How a line `distance` lines from the current one reads (D-023, the same rule as the desktop stage): its
 * opacity and its blur in dp (0 = sharp). Past lines dim evenly; coming lines fade and soften with every line.
 */
internal fun lyricDepth(distance: Int): Pair<Float, Float> = when {
    distance == 0 -> 1f to 0f
    distance < 0 -> (0.45f - 0.06f * (-distance - 1)).coerceAtLeast(0.2f) to 0f
    else -> (0.55f - 0.09f * (distance - 1)).coerceAtLeast(0.14f) to ((distance - 1) * 1.2f).coerceAtMost(4.5f)
}

/** The screen of [FullscreenLyrics] without its dialog window, so a test can draw it. */
@Composable
internal fun FullscreenLyricsContent(
    playback: Playback,
    core: PsytifyCore,
    lyrics: LyricsSnapshot?,
    cursor: LyricsCursor,
    onQueue: (() -> Unit)?,
    onConnect: (() -> Unit)? = null,
    onDismiss: () -> Unit,
) {
    val track = playback.snapshot.track
    val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    var showLines by rememberSaveable { mutableStateOf(true) }
    var large by rememberSaveable { mutableStateOf(false) }
    // The clip takes the cover's place as the background when the track has a suitable one and the person has not
    // chosen the cover (D-027); the choice is the stage's, kept by the core.
    val video by CoreHub.video.collectAsStateWithLifecycle()
    val chosen by CoreHub.settings.collectAsStateWithLifecycle()
    var clipOn by remember(chosen?.clip) { mutableStateOf(chosen?.clip ?: true) }
    Box(
        Modifier
            .fillMaxSize()
            .semantics { paneTitle = "Testo a schermo intero" }
            .background(MaterialTheme.colorScheme.background),
    ) {
        Backdrop(track?.coverUrl, landscape) {
            // Over the cover, under the scrims: the clip fades in once its first frame shows.
            ClipBackdrop(video, clipOn, playback, core)
        }
        val lines: @Composable (Modifier) -> Unit = { modifier ->
            Box(modifier) {
                if (showLines) {
                    FullLines(lyrics, cursor, core, large)
                } else {
                    BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Artwork(track?.coverUrl, Modifier.size(minOf(maxWidth, maxHeight)), shape = MoonShapes.Hero, large = true)
                    }
                }
            }
        }
        val linesButtons: @Composable () -> Unit = {
            FloatPill {
                FloatButton(
                    SimpIcons.Lyrics,
                    if (showLines) "Nascondi il testo" else "Mostra il testo",
                    { showLines = !showLines },
                    on = showLines,
                )
                if (video.offersClip()) {
                    // The way back to the cover, and to the clip again (a clip that did not open is tried again).
                    val failed = video.clipFailed()
                    FloatButton(
                        SimpIcons.Movie,
                        when {
                            failed -> "Riprova il videoclip"
                            clipOn -> "Mostra la copertina"
                            else -> "Mostra il videoclip"
                        },
                        {
                            if (failed) {
                                core.retryVideo()
                            } else {
                                clipOn = !clipOn
                                core.settings(SettingsAction.Clip(clipOn))
                            }
                        },
                        on = clipOn && !failed,
                    )
                }
                if (showLines) {
                    FloatButton(
                        if (large) SimpIcons.ZoomOut else SimpIcons.ZoomIn,
                        if (large) "Testo più piccolo" else "Testo più grande",
                        { large = !large },
                    )
                }
            }
        }
        if (landscape) {
            Row(
                Modifier
                    .fillMaxSize()
                    .displayCutoutPadding()
                    .windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Horizontal).union(FootInsets))
                    .padding(PsytifyLayout.S4),
            ) {
                Column(Modifier.weight(0.42f).fillMaxHeight()) {
                    FloatPill { CloseAndQueue(onDismiss, onQueue, onConnect) }
                    Spacer(Modifier.weight(1f))
                    Foot(playback, core)
                }
                Spacer(Modifier.width(PsytifyLayout.S6))
                Column(Modifier.weight(0.58f).fillMaxHeight()) {
                    lines(Modifier.weight(1f).fillMaxWidth())
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) { linesButtons() }
                }
            }
        } else {
            Column(
                Modifier
                    .fillMaxSize()
                    .displayCutoutPadding()
                    .windowInsetsPadding(FootInsets)
                    .padding(vertical = PsytifyLayout.S3),
            ) {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = PsytifyLayout.S4),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    FloatPill { CloseAndQueue(onDismiss, onQueue, onConnect) }
                    Spacer(Modifier.weight(1f))
                    linesButtons()
                }
                lines(Modifier.weight(1f).fillMaxWidth().padding(horizontal = PhoneGutter))
                Box(Modifier.padding(horizontal = PhoneGutter)) { Foot(playback, core) }
            }
        }
    }
}

/**
 * The cover on the whole screen, grey and darkened. Portrait: one blurred layer under the lines. Landscape: the
 * sharp cover as a square on the left, melting into the blurred one towards the lines (a horizontal mask), as in
 * the reference. The blur is real on Android 12 and later (`Modifier.blur`); before, it is the small copy of the
 * cover drawn large, which is soft, and the scrims do the rest. [clip] draws the music video over the cover and under
 * the scrims (D-027). No glow, no shadow (D-019).
 */
@Composable
private fun Backdrop(url: String?, landscape: Boolean, clip: @Composable () -> Unit = {}) {
    var small by remember(url) { mutableStateOf(url?.let { Covers.cached(it) }) }
    var sharp by remember(url) { mutableStateOf(url?.let { Covers.cachedLarge(it) }) }
    LaunchedEffect(url) {
        if (url == null) return@LaunchedEffect
        if (small == null) small = Covers.get(url)
        if (sharp == null) sharp = Covers.getLarge(url)
    }
    val floor = MaterialTheme.colorScheme.background
    val grey = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(BACKDROP_SATURATION) }) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val blurred = small ?: sharp
        val left = if (landscape) sharp else null
        if (left != null) {
            val side = maxOf(maxHeight, maxWidth * 0.6f)
            Image(
                left,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                colorFilter = grey,
                modifier = Modifier.size(side).align(Alignment.CenterStart),
            )
        }
        if (blurred != null) {
            Image(
                blurred,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                colorFilter = grey,
                modifier = Modifier
                    .fillMaxSize()
                    .blur(BackdropBlur, BlurredEdgeTreatment.Rectangle)
                    .then(
                        if (left != null) {
                            Modifier
                                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                                .drawWithContent {
                                    drawContent()
                                    drawRect(
                                        Brush.horizontalGradient(0.3f to Color.Transparent, 0.6f to Color.Black),
                                        blendMode = BlendMode.DstIn,
                                    )
                                }
                        } else {
                            Modifier
                        },
                    ),
            )
        }
        clip()
        Box(
            Modifier.fillMaxSize().drawBehind {
                val scrim = { alpha: Float -> floor.copy(alpha = alpha) }
                if (landscape) {
                    drawRect(Brush.horizontalGradient(0.3f to scrim(SCRIM_LIGHT), 0.6f to scrim(SCRIM_LYRICS)))
                    // The foot of the left column on the heaviest scrim, across the whole width so it has no
                    // side edge: it only deepens downwards.
                    drawRect(footScrim(floor, from = 0.3f, top = 0f))
                } else {
                    // The lines over the middle, then an even darkening down to the foot.
                    drawRect(footScrim(floor, from = 0.42f, top = SCRIM_LYRICS))
                }
            },
        )
    }
}

/**
 * A vertical scrim that holds [top] down to [from] (a fraction of the height) and then deepens to [SCRIM_FOOT]
 * by [FOOT_FULL] along a smoothstep, in small steps, so the darkening shows no line, band or shape of its own
 * behind the title, artist and transport (owner, 2026-12-10: the old two-stop ramp read as a cut).
 */
private fun footScrim(floor: Color, from: Float, top: Float): Brush {
    val steps = 12
    val stops = Array(steps + 3) { i ->
        when (i) {
            0 -> 0f to floor.copy(alpha = top)
            steps + 2 -> 1f to floor.copy(alpha = SCRIM_FOOT)
            else -> {
                val t = (i - 1).toFloat() / steps
                val eased = t * t * (3f - 2f * t)
                (from + (FOOT_FULL - from) * t) to floor.copy(alpha = top + (SCRIM_FOOT - top) * eased)
            }
        }
    }
    return Brush.verticalGradient(*stops)
}

/** The backdrop's blur (Android 12 and later). */
private val BackdropBlur = 28.dp

/** How opaque a [FloatPill]'s surface is: it must read on the darkest backdrop and still let the cover through. */
private const val FLOAT_PILL_ALPHA = 0.88f

/**
 * A small floating group of round buttons on a translucent surface one step above the darkened backdrop
 * (`surface-elevated`), the same for the close and queue pair and the lyrics pair. No glow, no shadow (D-019).
 */
@Composable
private fun FloatPill(content: @Composable RowScope.() -> Unit) {
    Row(
        Modifier
            .clip(MoonShapes.Pill)
            .background(MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = FLOAT_PILL_ALPHA))
            .padding(PsytifyLayout.S1),
        verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

/** A round button of a [FloatPill]; [on] lights it (the lyrics shown) with a soft fill, so it is not colour alone. */
@Composable
private fun FloatButton(icon: ImageVector, label: String, onClick: () -> Unit, on: Boolean? = null) {
    val colors = MaterialTheme.colorScheme
    RoundIconButton(
        icon,
        label,
        onClick,
        container = if (on == true) colors.surfaceBright else Color.Transparent,
        tint = colors.onSurface,
        state = on?.let { if (it) "attivo" else "disattivato" },
    )
}

@Composable
private fun CloseAndQueue(onDismiss: () -> Unit, onQueue: (() -> Unit)?, onConnect: (() -> Unit)?) {
    FloatButton(SimpIcons.KeyboardArrowDown, "Esci dallo schermo intero", onDismiss)
    if (onQueue != null) FloatButton(SimpIcons.QueueMusic, "Coda", onQueue)
    if (onConnect != null) FloatButton(SimpIcons.Speaker, "Connetti a un dispositivo", onConnect)
}

/**
 * The edges a button's glyph sits inside its touch box: a 48 dp box around a 24 dp glyph leaves 12 dp. The foot's
 * outer buttons bleed out by this much so their glyphs, not their boxes, line up with the title and the seek line.
 */
private val GlyphInset = (PsytifyLayout.S7 - PsytifyLayout.S5) / 2

/** [Modifier.fillMaxWidth] that reaches [bleed] further on each side, centred: the content lands outside the gutter. */
private fun Modifier.bleedWidth(bleed: Dp): Modifier = layout { measurable, constraints ->
    val extra = bleed.roundToPx() * 2
    val width = if (constraints.hasBoundedWidth) constraints.maxWidth + extra else constraints.maxWidth
    val placeable = measurable.measure(constraints.copy(minWidth = width, maxWidth = width))
    layout(constraints.maxWidth, placeable.height) { placeable.place(-extra / 2, 0) }
}

/** The bottom edge a gesture or the navigation bar takes, kept clear of the foot even while the bars are hidden. */
private val FootInsets: WindowInsets
    @Composable get() = WindowInsets.navigationBars.union(WindowInsets.systemGestures).only(WindowInsetsSides.Bottom)

/**
 * The foot: title and artist with the heart on the right, the thin seek line with its times, and the transport.
 * Every row shares the same two edges (the gutter): text and glyphs line up with the seek line, and the heart
 * and the transport's outer buttons bleed their empty touch margin outside it.
 */
@Composable
private fun Foot(playback: Playback, core: PsytifyCore) {
    val snapshot = playback.snapshot
    val track = snapshot.track
    val colors = MaterialTheme.colorScheme
    val liked = snapshot.liked
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(
                    track?.title.orEmpty(),
                    style = PsytifyText.SECTION_TITLE,
                    color = colors.onSurface,
                    maxLines = 1,
                    modifier = Modifier.fillMaxWidth().titleMarquee(),
                )
                Text(track?.artist.orEmpty(), style = PsytifyText.BODY, color = colors.onSurfaceVariant, maxLines = 1)
            }
            // The heart rides on the title row (a like belongs to the track); its glyph meets the right edge.
            RoundIconButton(
                if (liked) SimpIcons.Favorite else SimpIcons.FavoriteBorder,
                if (liked) "Togli dai preferiti" else "Aggiungi ai preferiti",
                { core.toggleLike() },
                modifier = Modifier.offset(x = GlyphInset),
                container = Color.Transparent,
                tint = colors.onSurface,
                state = if (liked) "nei preferiti" else null,
            )
        }
        Spacer(Modifier.height(PsytifyLayout.S1))
        PlaybackControls(playback, core, straight = true)
        FootTransport(snapshot.state is PlayerState.Playing, snapshot.state is PlayerState.Loading, snapshot.shuffle, snapshot.repeat, snapshot.hasNext, core)
    }
}

/**
 * The compact transport (D-020, sized for the foot): five controls, symmetric around the play pill so it sits on the
 * exact middle: shuffle and repeat as quiet circles (filled while on), previous and next as light outline glyphs,
 * the pill in the middle (the one filled control). One row, one vertical axis, the outer glyphs on the gutter's edges.
 */
@Composable
private fun FootTransport(
    playing: Boolean,
    loading: Boolean,
    shuffle: Boolean,
    repeat: RepeatMode,
    hasNext: Boolean,
    core: PsytifyCore,
) {
    val colors = MaterialTheme.colorScheme
    val toggle = { on: Boolean -> if (on) colors.surfaceContainerHighest else Color.Transparent }
    Row(
        Modifier.bleedWidth(GlyphInset),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RoundIconButton(
            SimpIcons.Shuffle,
            "Riproduzione casuale",
            { core.playback(PlaybackAction.ToggleShuffle) },
            size = PsytifyLayout.S7,
            container = toggle(shuffle),
            tint = if (shuffle) colors.onSurface else colors.onSurfaceVariant,
            state = if (shuffle) "attiva" else "disattivata",
        )
        LightSkipButton(next = false, onClick = { core.playback(PlaybackAction.Previous) })
        PlayPill(
            playing = playing,
            loading = loading,
            container = colors.surfaceContainerHighest,
            onClick = { core.playback(PlaybackAction.Toggle) },
        )
        LightSkipButton(next = true, onClick = { core.playback(PlaybackAction.Next) }, enabled = hasNext)
        RoundIconButton(
            if (repeat == RepeatMode.ONE) SimpIcons.RepeatOne else SimpIcons.Repeat,
            "Ripeti",
            { core.playback(PlaybackAction.CycleRepeat) },
            size = PsytifyLayout.S7,
            container = toggle(repeat != RepeatMode.OFF),
            tint = if (repeat != RepeatMode.OFF) colors.onSurface else colors.onSurfaceVariant,
            state = when (repeat) {
                RepeatMode.OFF -> "disattivato"
                RepeatMode.ALL -> "tutta la coda"
                RepeatMode.ONE -> "questo brano"
            },
        )
    }
}

@Composable
private fun CollapseButton(onDismiss: () -> Unit) {
    IconButton(onClick = onDismiss) {
        Icon(SimpIcons.FullscreenExit, contentDescription = "Esci dallo schermo intero", tint = MaterialTheme.colorScheme.onSurface)
    }
}

@Composable
private fun Transport(playback: Playback, core: PsytifyCore, small: Boolean) {
    val snapshot = playback.snapshot
    PlayerControlLayout(
        ControlState(
            isPlaying = snapshot.state is PlayerState.Playing,
            isShuffle = snapshot.shuffle,
            repeat = snapshot.repeat,
            isPreviousAvailable = true,
            isNextAvailable = snapshot.hasNext,
        ),
        isSmallSize = small,
    ) { event ->
        core.playback(
            when (event) {
                ControlEvent.Shuffle -> PlaybackAction.ToggleShuffle
                ControlEvent.Previous -> PlaybackAction.Previous
                ControlEvent.PlayPause -> PlaybackAction.Toggle
                ControlEvent.Next -> PlaybackAction.Next
                ControlEvent.Repeat -> PlaybackAction.CycleRepeat
            },
        )
    }
}

/**
 * The lines: the current one bright and held at the upper middle, the others by [lyricDepth] (real blur on
 * Android 12 and later, opacity alone before); a tap seeks to a line. Reduced motion: the list jumps.
 */
@Composable
private fun FullLines(lyrics: LyricsSnapshot?, cursor: LyricsCursor, core: PsytifyCore, large: Boolean) {
    val style = if (large) PsytifyText.PAGE_TITLE else LyricStyle
    when (val status = lyrics?.status) {
        null, LyricsStatus.Loading -> LyricsNote("Carico il testo…")
        LyricsStatus.NoTrack -> LyricsNote("Scegli un brano per leggere il testo.")
        LyricsStatus.Missing -> LyricsNote("Nessun testo per questo brano.")
        is LyricsStatus.Failed -> LyricsNote(status.message)
        is LyricsStatus.Plain -> Text(
            status.text,
            style = style,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        )
        is LyricsStatus.Synced -> BoxWithConstraints(Modifier.fillMaxSize()) {
            val list = rememberLazyListState()
            val current = cursor.line?.toInt()
            val still = LocalReduceMotion.current
            LaunchedEffect(current) {
                val target = (current ?: 0).coerceAtLeast(0)
                if (still) list.scrollToItem(target) else list.animateScrollToItem(target)
            }
            LazyColumn(
                Modifier
                    .fillMaxSize()
                    // The lines fade in and out at the edges of their frame instead of being cut.
                    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                    .drawWithContent {
                        drawContent()
                        drawRect(
                            Brush.verticalGradient(0f to Color.Transparent, 0.1f to Color.Black, 0.86f to Color.Black, 1f to Color.Transparent),
                            blendMode = BlendMode.DstIn,
                        )
                    },
                state = list,
                // Room above and below, so the first and last lines can sit at the upper middle too.
                contentPadding = androidx.compose.foundation.layout.PaddingValues(top = maxHeight * 0.38f, bottom = maxHeight * 0.62f),
            ) {
                itemsIndexed(status.lines, key = { index, _ -> index }) { index, line ->
                    val (alpha, soft) = lyricDepth(index - (current ?: -1))
                    Text(
                        if (line.pause) "…" else line.text,
                        style = style,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = alpha),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClickLabel = "Vai a questo verso") { core.lyricsSeek(lyrics.version, index.toUInt()) }
                            .padding(vertical = PsytifyLayout.S2)
                            .then(if (soft > 0f) Modifier.blur(soft.dp, BlurredEdgeTreatment.Unbounded) else Modifier),
                    )
                }
            }
        }
    }
}

/** The lines at the phone's lyric size (`TYPE_LYRIC`, 22 / 30); «Testo più grande» takes the page title (26 / 32). */
private val LyricStyle = PsytifyText.PAGE_TITLE.copy(
    fontSize = PsytifyType.TYPE_LYRIC.size.sp,
    lineHeight = PsytifyType.TYPE_LYRIC.lineHeight.sp,
    fontWeight = FontWeight(PsytifyType.TYPE_LYRIC.weight),
)

/**
 * The clip on the whole screen, landscape, 16:9 on black. A tap shows the title, the progress and the
 * transport, which hide again after [CONTROLS_HIDE_MS] without a touch (one timer, only while they
 * show); back leaves. It reuses the Now Playing slot's player: muted ExoPlayer aligned to the core's audio.
 */
@Composable
fun FullscreenVideo(playback: Playback, core: PsytifyCore, onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss, properties = FullProperties) {
        Immersive(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
        ForceDarkContent {
            val video by CoreHub.video.collectAsStateWithLifecycle()
            val track = playback.snapshot.track
            LifecycleStartEffect(core) {
                core.showVideo(true)
                onStopOrDispose { core.showVideo(false) }
            }
            val status = video?.status
            val seq = (status as? ClipStatus.Ready)?.seq
            var framed by remember { mutableStateOf(false) }
            var controls by remember { mutableStateOf(true) }
            var touches by remember { mutableIntStateOf(0) }
            LaunchedEffect(controls, touches) {
                if (controls) {
                    delay(CONTROLS_HIDE_MS)
                    controls = false
                }
            }
            Box(
                Modifier
                    .fillMaxSize()
                    .background(Color.Black)
                    .semantics { paneTitle = "Video a schermo intero" }
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                        controls = !controls
                    },
                contentAlignment = Alignment.Center,
            ) {
                if (seq != null) {
                    ClipPlayer(core, seq, playback, onFrame = { framed = true }, onStopped = { framed = false }, Modifier)
                }
                if (!framed) Artwork(track?.coverUrl, Modifier.size(160.dp), large = true)
                ClipNote(status, framed, core, Modifier.align(Alignment.TopStart))
                if (controls) {
                    Column(
                        Modifier
                            .fillMaxSize()
                            .displayCutoutPadding()
                            .pointerInput(Unit) {
                                awaitPointerEventScope {
                                    while (true) {
                                        awaitPointerEvent(PointerEventPass.Initial)
                                        touches++
                                    }
                                }
                            },
                        verticalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Row(
                            Modifier.fillMaxWidth().background(Color.Black.copy(alpha = 0.6f)).padding(horizontal = 12.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f).padding(start = 8.dp)) {
                                Text(track?.title.orEmpty(), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                                Text(track?.artist.orEmpty(), style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                            }
                            CollapseButton(onDismiss)
                        }
                        Column(Modifier.fillMaxWidth().background(Color.Black.copy(alpha = 0.6f)).padding(bottom = 4.dp)) {
                            PlaybackControls(playback, core)
                            Transport(playback, core, small = true)
                        }
                    }
                }
            }
        }
    }
}
