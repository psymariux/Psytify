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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.paneTitle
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
 * The lyrics on the whole screen: landscape puts the cover on the left and the lines on the right;
 * portrait a small cover and the title on top and the lines under them. The progress and the transport
 * stay at the bottom. The cursor is the sheet's, so nothing here runs a clock of its own beyond the times.
 */
@Composable
fun FullscreenLyrics(
    playback: Playback,
    core: PsytifyCore,
    lyrics: LyricsSnapshot?,
    cursor: LyricsCursor,
    color: Color,
    onDismiss: () -> Unit,
) {
    Dialog(onDismissRequest = onDismiss, properties = FullProperties) {
        Immersive(ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR)
        ForceDarkContent {
            val snapshot = playback.snapshot
            val track = snapshot.track
            val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
            val endColor = PsytifyM3Colors.PLAYER_BACKDROP
            Column(
                Modifier
                    .fillMaxSize()
                    .semantics { paneTitle = "Testo a schermo intero" }
                    .background(endColor)
                    .drawBehind {
                        drawRect(Brush.linearGradient(listOf(color, endColor), start = GradientCw135.start, end = GradientCw135.end))
                    }
                    .displayCutoutPadding()
                    .padding(top = 12.dp, bottom = 8.dp),
            ) {
                if (landscape) {
                    Row(Modifier.weight(1f).fillMaxWidth().padding(horizontal = PhoneGutter)) {
                        Column(
                            Modifier.weight(0.4f).fillMaxSize().padding(end = 20.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            BoxWithConstraints(Modifier.weight(1f, fill = false).fillMaxWidth(), contentAlignment = Alignment.Center) {
                                Artwork(track?.coverUrl, Modifier.size(minOf(maxWidth, maxHeight)), large = true)
                            }
                            Text(
                                track?.title.orEmpty(),
                                style = MaterialTheme.typography.titleMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                modifier = Modifier.padding(top = 8.dp).titleMarquee(),
                            )
                            Text(track?.artist.orEmpty(), style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                        }
                        Box(Modifier.weight(0.6f).fillMaxSize()) {
                            FullLines(lyrics, cursor, core)
                        }
                        CollapseButton(onDismiss)
                    }
                } else {
                    Row(
                        Modifier.fillMaxWidth().padding(horizontal = PhoneGutter),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Artwork(track?.coverUrl, Modifier.size(56.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                track?.title.orEmpty(),
                                style = MaterialTheme.typography.titleMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                modifier = Modifier.fillMaxWidth().titleMarquee(),
                            )
                            Text(track?.artist.orEmpty(), style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                        }
                        CollapseButton(onDismiss)
                    }
                    Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = PhoneGutter)) {
                        FullLines(lyrics, cursor, core)
                    }
                }
                PlaybackControls(playback, core)
                Transport(playback, core, small = landscape)
            }
        }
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

/** The lines: the current one lit and held at the upper third; a tap seeks to a line. */
@Composable
private fun FullLines(lyrics: LyricsSnapshot?, cursor: LyricsCursor, core: PsytifyCore) {
    when (val status = lyrics?.status) {
        null, LyricsStatus.Loading -> LyricsNote("Carico il testo…")
        LyricsStatus.NoTrack -> LyricsNote("Scegli un brano per leggere il testo.")
        LyricsStatus.Missing -> LyricsNote("Nessun testo per questo brano.")
        is LyricsStatus.Failed -> LyricsNote(status.message)
        is LyricsStatus.Plain -> Text(
            status.text,
            style = PsytifyText.SECTION_TITLE,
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
                Modifier.fillMaxSize(),
                state = list,
                // Room above and below, so the first and last lines can sit at the upper third too.
                contentPadding = androidx.compose.foundation.layout.PaddingValues(top = maxHeight / 3, bottom = maxHeight * 2 / 3),
            ) {
                itemsIndexed(status.lines, key = { index, _ -> index }) { index, line ->
                    Text(
                        if (line.pause) "…" else line.text,
                        style = PsytifyText.PAGE_TITLE,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = if (index == current) 1f else 0.42f),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClickLabel = "Vai a questo verso") { core.lyricsSeek(lyrics.version, index.toUInt()) }
                            .padding(vertical = 6.dp),
                    )
                }
            }
        }
    }
}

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
