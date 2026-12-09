// Started from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/MiniPlayer.kt (the flat Android card).
// Changes: data from Psytify's `PlaybackSnapshot` instead of the SharedViewModel; drawn as Psytify's Moonlit
// pill (D-017): round cover, title and artist, the heart, the play disc, a thin progress line; the jam's LIVE
// mark is Psytify's own.
package dev.psytify.app.ui.m3

import android.os.SystemClock
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.psytify.app.core.Playback
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.SocialMarks
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How often the progress line moves while a track plays and the card is on screen. */
private const val PROGRESS_TICK_MS = 250L

/**
 * The floating pill above the bar (D-017): the round cover, title and artist, the heart and the play disc,
 * the progress as a thin line along its floor. A tap opens Now Playing; dragging the text right or left goes to the
 * previous or next track; pulling the card down stops playback.
 */
@Composable
fun MiniPlayer(
    playback: Playback,
    marks: SocialMarks,
    send: (PlaybackAction) -> Unit,
    onLike: () -> Unit,
    onOpen: () -> Unit,
    onJam: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val snapshot = playback.snapshot
    val track = snapshot.track ?: return
    val scope = rememberCoroutineScope()
    val offsetX = remember { Animatable(0f) }
    val offsetY = remember { Animatable(0f) }
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(playback, snapshot.running) {
        now = SystemClock.elapsedRealtime()
        while (snapshot.running) {
            delay(PROGRESS_TICK_MS)
            now = SystemClock.elapsedRealtime()
        }
    }
    val duration = track.durationMs.toLong()
    val progress = if (duration > 0) playback.positionMs(now).toFloat() / duration else 0f
    val isPlaying = snapshot.state is PlayerState.Playing
    val loading = snapshot.state is PlayerState.Loading
    val colors = MaterialTheme.colorScheme

    Box(
        modifier
            .offset { IntOffset(0, offsetY.value.roundToInt()) }
            .shadow(PsytifyLayout.S4, MoonShapes.Pill, ambientColor = colors.scrim, spotColor = colors.scrim)
            .clip(MoonShapes.Pill)
            .background(colors.surfaceContainerHigh)
            .clickable(onClickLabel = "Apri In riproduzione", onClick = onOpen)
            .semantics {
                customActions = listOf(
                    CustomAccessibilityAction("Successivo") { send(PlaybackAction.Next); true },
                    CustomAccessibilityAction("Precedente") { send(PlaybackAction.Previous); true },
                    CustomAccessibilityAction("Ferma la riproduzione") { send(PlaybackAction.ClearQueue); true },
                )
            }
            .pointerInput(Unit) {
                detectVerticalDragGestures(
                    onVerticalDrag = { change, dragAmount ->
                        if (offsetY.value + dragAmount > 0) {
                            change.consume()
                            scope.launch { offsetY.snapTo(offsetY.value + 2 * dragAmount) }
                        }
                    },
                    onDragCancel = { scope.launch { offsetY.animateTo(0f) } },
                    onDragEnd = {
                        scope.launch {
                            if (offsetY.value > 70) send(PlaybackAction.ClearQueue)
                            offsetY.animateTo(0f)
                        }
                    },
                )
            },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxSize().padding(start = PsytifyLayout.S2, end = PsytifyLayout.S2)) {
            Box(Modifier.weight(1f).fillMaxHeight()) {
                Row(
                    Modifier
                        .fillMaxHeight()
                        .offset { IntOffset(offsetX.value.roundToInt(), 0) }
                        .pointerInput(Unit) {
                            fun settle() {
                                scope.launch {
                                    if (offsetX.value > 200) {
                                        send(PlaybackAction.Previous)
                                    } else if (offsetX.value < -120) {
                                        send(PlaybackAction.Next)
                                    }
                                    offsetX.animateTo(0f)
                                }
                            }
                            detectHorizontalDragGestures(
                                onHorizontalDrag = { change, dragAmount ->
                                    change.consume()
                                    scope.launch { offsetX.snapTo(offsetX.value + dragAmount * 2) }
                                },
                                onDragCancel = ::settle,
                                onDragEnd = ::settle,
                            )
                        },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Artwork(track.coverUrl, Modifier.size(PsytifyLayout.S7), shape = CircleShape)
                    Spacer(Modifier.width(PsytifyLayout.S3))
                    val still = LocalReduceMotion.current
                    AnimatedContent(
                        targetState = track,
                        modifier = Modifier.weight(1f),
                        contentAlignment = Alignment.CenterStart,
                        transitionSpec = {
                            if (still) {
                                fadeIn() togetherWith fadeOut()
                            } else {
                                (slideInHorizontally { width -> width } + fadeIn())
                                    .togetherWith(slideOutHorizontally { width -> width } + fadeOut())
                            }.using(SizeTransform(clip = false))
                        },
                        contentKey = { it.id },
                        label = "miniTrack",
                    ) { shown ->
                        Column(Modifier.wrapContentHeight()) {
                            Text(
                                text = shown.title,
                                style = PsytifyText.TRACK_TITLE,
                                color = colors.onSurface,
                                maxLines = 1,
                                modifier = Modifier.fillMaxWidth().titleMarquee(),
                            )
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (marks.jam) {
                                    LiveMark(marks, onJam)
                                }
                                Text(
                                    text = shown.artist,
                                    style = PsytifyText.SECONDARY_BODY,
                                    maxLines = 1,
                                    color = colors.onSurfaceVariant,
                                    modifier = Modifier.weight(1f).titleMarquee(),
                                )
                            }
                        }
                    }
                }
            }
            Box(Modifier.size(PsytifyLayout.S7), contentAlignment = Alignment.Center) {
                HeartCheckBox(checked = snapshot.liked, size = 24, tint = colors.onSurface, onStateChange = onLike)
            }
            Spacer(Modifier.width(PsytifyLayout.S1))
            Box(
                Modifier.size(PsytifyLayout.CONTROL_LARGE).clip(CircleShape).background(colors.onSurface),
                contentAlignment = Alignment.Center,
            ) {
                val playColor = colors.background
                Crossfade(targetState = loading, label = "miniLoading") { busy ->
                    if (busy) {
                        Box(Modifier.size(PsytifyLayout.CONTROL_LARGE), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator(Modifier.size(18.dp), color = playColor, strokeWidth = 2.dp)
                        }
                    } else {
                        PlayPauseButton(isPlaying = isPlaying, modifier = Modifier.size(PsytifyLayout.CONTROL_LARGE), tint = playColor) {
                            send(PlaybackAction.Toggle)
                        }
                    }
                }
            }
        }
        // The progress: a thin line along the pill's floor, kept inside its round ends.
        ThinProgress(
            progress,
            Modifier
                .align(Alignment.BottomCenter)
                .padding(horizontal = PsytifyLayout.S6)
                .padding(bottom = 3.dp),
            color = colors.onSurface.copy(alpha = 0.75f),
            track = colors.onSurface.copy(alpha = 0.10f),
        )
    }
}

/** In a jam: «LIVE» (or «JAM» while connecting) before the artist; a tap opens the Jam. */
@Composable
private fun LiveMark(marks: SocialMarks, onJam: () -> Unit) {
    val label = if (marks.live) "Jam dal vivo, ${marks.members} persone" else "Jam, connessione in corso"
    Text(
        if (marks.live) "LIVE" else "JAM",
        style = PsytifyText.METADATA,
        color = if (marks.live) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier
            .padding(end = 4.dp)
            .clip(CircleShape)
            .background(if (marks.live) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHighest)
            .clickable(onClick = onJam)
            .semantics { contentDescription = label }
            .padding(horizontal = PsytifyLayout.S1 + 2.dp),
    )
}
