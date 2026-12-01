// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/MiniPlayer.kt (the flat Android card).
// Changes: data from Psytify's `PlaybackSnapshot` instead of the SharedViewModel; the wavy progress ring
// (Material3 1.4 expressive) is the stable CircularProgressIndicator; glass through `Modifier.glass`, no explicit badge,
// or desktop bar; the jam's LIVE mark is Psytify's own.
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
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.psytify.app.core.Playback
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.SocialMarks
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How often the ring moves while a track plays and the card is on screen. */
private const val PROGRESS_TICK_MS = 250L

/**
 * The floating pill above the bar: the artwork in its progress ring, title and artist, the heart and
 * play/pause in filled circles. A tap opens Now Playing; dragging the text right or left goes to the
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
    val textColor = MaterialTheme.colorScheme.onSurface
    val controlSize = 40.dp

    Card(
        shape = CircleShape,
        // The flat colour is painted by `glass` (a translucent glass in Liquid Glass).
        colors = CardDefaults.cardColors(containerColor = Color.Transparent, disabledContainerColor = Color.Transparent),
        modifier = modifier
            .offset { IntOffset(0, offsetY.value.roundToInt()) }
            .glass(CircleShape, MaterialTheme.colorScheme.surfaceContainer)
            .clip(CircleShape)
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
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxSize()) {
            Spacer(Modifier.size(8.dp))
            Box(Modifier.weight(1f)) {
                Row(
                    Modifier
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
                ) {
                    Box(Modifier.size(40.dp).align(Alignment.CenterVertically), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(
                            progress = { progress.coerceIn(0f, 1f) },
                            modifier = Modifier.fillMaxSize(),
                            color = MaterialTheme.colorScheme.primary,
                            trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                            strokeWidth = 3.dp,
                            strokeCap = StrokeCap.Round,
                            gapSize = 0.dp,
                        )
                        Artwork(track.coverUrl, Modifier.size(26.dp), shape = CircleShape)
                    }
                    Spacer(Modifier.width(10.dp))
                    val still = LocalReduceMotion.current
                    AnimatedContent(
                        targetState = track,
                        modifier = Modifier.weight(1f).fillMaxHeight(),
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
                        Column(Modifier.wrapContentHeight().align(Alignment.CenterVertically)) {
                            Text(
                                text = shown.title,
                                style = MaterialTheme.typography.titleSmall,
                                color = textColor,
                                maxLines = 1,
                                modifier = Modifier.fillMaxWidth().titleMarquee(),
                            )
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (marks.jam) {
                                    LiveMark(marks, onJam)
                                }
                                Text(
                                    text = shown.artist,
                                    style = MaterialTheme.typography.bodySmall.copy(fontSize = 10.sp),
                                    maxLines = 1,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.weight(1f).titleMarquee(),
                                )
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.width(8.dp))
            Box(
                Modifier.size(controlSize).background(MaterialTheme.colorScheme.surfaceContainerHighest, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                HeartCheckBox(checked = snapshot.liked, size = 30, tint = textColor, onStateChange = onLike)
            }
            Spacer(Modifier.width(8.dp))
            Box(
                Modifier.size(controlSize).background(MaterialTheme.colorScheme.primary, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                val playColor = MaterialTheme.colorScheme.onPrimary
                Crossfade(targetState = loading, label = "miniLoading") { busy ->
                    if (busy) {
                        Box(Modifier.size(controlSize), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator(Modifier.size(18.dp), color = playColor, strokeWidth = 3.dp)
                        }
                    } else {
                        PlayPauseButton(isPlaying = isPlaying, modifier = Modifier.size(controlSize), tint = playColor) {
                            send(PlaybackAction.Toggle)
                        }
                    }
                }
            }
            Spacer(Modifier.width(8.dp))
        }
    }
}

/** In a jam: «LIVE» (or «JAM» while connecting) before the artist; a tap opens the Jam. */
@Composable
private fun LiveMark(marks: SocialMarks, onJam: () -> Unit) {
    val label = if (marks.live) "Jam dal vivo, ${marks.members} persone" else "Jam, connessione in corso"
    Text(
        if (marks.live) "LIVE" else "JAM",
        style = MaterialTheme.typography.bodySmall.copy(fontSize = 9.sp),
        color = if (marks.live) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier
            .padding(end = 4.dp)
            .clip(CircleShape)
            .background(if (marks.live) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHighest)
            .clickable(onClick = onJam)
            .semantics { contentDescription = label }
            .padding(horizontal = 5.dp),
    )
}
