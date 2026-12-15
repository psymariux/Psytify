// Started from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/MiniPlayer.kt (the flat Android card).
// Changes: data from Psytify's `PlaybackSnapshot` instead of the SharedViewModel; drawn as Psytify's hybrid
// card (D-020): rounded cover, title and artist, the heart, the dark play pill, the light next glyph, a thin
// progress line on the card's bottom edge; flat (D-019); the jam's LIVE mark is Psytify's own.
package dev.psytify.app.ui.m3

import androidx.compose.animation.AnimatedContent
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.draw.clip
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
import dev.psytify.app.design.PsytifyShape
import dev.psytify.app.ui.icon.Favorite
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.Speaker
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.SocialMarks
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/**
 * The floating card above the bar (D-020, the owner's hybrid of the V2 card): a calm `surface-container-high`
 * card with tile corners, no shadow; the rounded cover, title and artist, then the heart (primary text colour,
 * filled when liked), the play pill (the one filled control, one surface step above the card) and next as a
 * light outline glyph, every glyph 24 dp. The progress is a thin line on the card's bottom edge, inset by its
 * radius. A tap opens Now Playing; dragging the text right or left goes to the previous or next track (also the
 * accessibility actions); pulling the card down stops playback.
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
    remoteDevice: String? = null,
    onConnect: (() -> Unit)? = null,
) {
    val snapshot = playback.snapshot
    val track = snapshot.track ?: return
    val scope = rememberCoroutineScope()
    val offsetX = remember { Animatable(0f) }
    val offsetY = remember { Animatable(0f) }
    val duration = track.durationMs.toLong()
    val isPlaying = snapshot.state is PlayerState.Playing
    val loading = snapshot.state is PlayerState.Loading
    val colors = MaterialTheme.colorScheme

    Box(
        modifier
            .offset { IntOffset(0, offsetY.value.roundToInt()) }
            .clip(MoonShapes.Tile)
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
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxSize().padding(start = PsytifyLayout.S2)) {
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
                    // 44 dp, so the progress line on the card's edge keeps clear of the cover.
                    Artwork(track.coverUrl, Modifier.size(PsytifyLayout.CONTROL_LARGE), shape = MoonShapes.Soft)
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
                                    text = if (remoteDevice != null) "In riproduzione su $remoteDevice" else shown.artist,
                                    style = PsytifyText.SECONDARY_BODY,
                                    maxLines = 1,
                                    color = if (remoteDevice != null) colors.primary else colors.onSurfaceVariant,
                                    modifier = Modifier.weight(1f).titleMarquee(),
                                )
                            }
                        }
                    }
                }
            }
            if (onConnect != null) {
                RoundIconButton(
                    SimpIcons.Speaker,
                    if (remoteDevice != null) "In riproduzione su $remoteDevice" else "Connetti a un dispositivo",
                    onConnect,
                    size = PsytifyLayout.S7,
                    tint = if (remoteDevice != null) colors.primary else colors.onSurfaceVariant,
                    container = Color.Transparent,
                    iconSize = PsytifyLayout.S5,
                )
            }
            RoundIconButton(
                if (snapshot.liked) SimpIcons.Favorite else SimpIcons.FavoriteBorder,
                if (snapshot.liked) "Togli da Brani che ti piacciono" else "Aggiungi a Brani che ti piacciono",
                onLike,
                size = PsytifyLayout.S7,
                tint = colors.onSurface,
                container = Color.Transparent,
                iconSize = PsytifyLayout.S5,
                state = if (snapshot.liked) "Ti piace" else "Non ti piace",
            )
            PlayPill(
                playing = isPlaying,
                loading = loading,
                container = colors.surfaceBright,
                onClick = { send(PlaybackAction.Toggle) },
            )
            LightSkipButton(next = true, onClick = { send(PlaybackAction.Next) }, enabled = snapshot.hasNext)
        }
        // The progress: a thin line on the card's bottom edge, inset by its corner radius.
        // Read inside the line's draw, so a frame redraws the line and nothing else of the card.
        val position = rememberPlaybackPosition(playback)
        ThinProgress(
            { if (duration > 0) position.value.toFloat() / duration else 0f },
            Modifier
                .align(Alignment.BottomCenter)
                .padding(horizontal = PsytifyShape.TILE)
                .padding(bottom = 2.dp),
            color = colors.onSurface,
            track = colors.outlineVariant,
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
