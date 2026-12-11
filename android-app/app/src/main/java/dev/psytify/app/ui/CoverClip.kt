// Psytify. The music video in the cover's place (D-027).
// Changes: new file. When the setting «Videoclip al posto della copertina» is on, the track has a suitable clip and
// the person has not chosen the cover, the clip takes the cover's place: in the stage's cover slot (same size and
// round corners, the whole 16:9 frame centred, bars of the ground above and below) and as the full-screen lyrics'
// background (full-bleed, cropped, under the same scrims as the cover). The lyrics stay where they are. The cover
// shows until the clip's first frame (the clip fades in over it, no flash) and again if it fails or is switched
// off. The clip plays muted and aligned to the core's audio, as the clip always did (see `ClipPlayer`): the audio is
// still the track's.
package dev.psytify.app.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.lifecycle.compose.LifecycleStartEffect
import dev.psytify.app.core.Playback
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.rust.ClipStatus
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.VideoSnapshot

/** The dissolve between the cover and the clip. */
private const val SWAP_MS = 300

/**
 * The track has a clip that can take the cover's place: the setting is on (otherwise the core says it has none),
 * the server's video is a music video of the track (not a lyric video or an audio upload: `Unsuitable`).
 */
internal fun VideoSnapshot?.offersClip(): Boolean =
    this != null && hasClip && status !is ClipStatus.Unsuitable

/** The clip is the one that did not open: «Riprova» is the control's job. */
internal fun VideoSnapshot?.clipFailed(): Boolean = this?.status is ClipStatus.Failed

/** What a face that shows the clip over the cover needs to draw it. */
private class ClipFace(
    /** The player exists (the clip is on its way, on screen or dissolving back to the cover). */
    val playerUp: Boolean,
    val seq: ULong?,
    /** 0 = the cover, 1 = the clip. */
    val fade: Float,
    val onFrame: () -> Unit,
    val onStopped: () -> Unit,
)

/**
 * The clip's life for one face. The core is asked for the clip only while [wanted] (the face is in front, the
 * clip is on offer and the person chose the video) and the app is in front, and the player exists only while the
 * clip shows (and for the dissolve back): with the setting off, or the cover chosen, nothing is asked, loaded or
 * decoded. Under reduced motion the swap is a cut. [onClipShown] says whether the clip's frames are on screen.
 */
@Composable
private fun rememberClipFace(
    video: VideoSnapshot?,
    wanted: Boolean,
    core: PsytifyCore,
    onClipShown: (Boolean) -> Unit,
): ClipFace {
    val on = wanted && video.offersClip() && !video.clipFailed()
    LifecycleStartEffect(on) {
        if (on) core.showVideo(true)
        onStopOrDispose { if (on) core.showVideo(false) }
    }
    val status = video?.status
    var heldSeq by remember { mutableStateOf<ULong?>(null) }
    if (on && status is ClipStatus.Ready) heldSeq = status.seq
    var framed by remember { mutableStateOf(false) }
    val still = LocalReduceMotion.current
    val fade by animateFloatAsState(
        if (on && framed) 1f else 0f,
        tween(if (still) 0 else SWAP_MS),
        label = "cover-clip",
    )
    val visible = on && framed
    LaunchedEffect(visible) { onClipShown(visible) }
    // The player stays for the dissolve back to the cover, then goes.
    val seq = heldSeq
    val playerUp = seq != null && ((on && status is ClipStatus.Ready) || fade > 0f)
    if (!playerUp) {
        framed = false
        if (!on) heldSeq = null
    }
    return ClipFace(playerUp, seq, fade, onFrame = { framed = true }, onStopped = { framed = false })
}

/**
 * The cover slot: [cover] normally; the clip, dissolving in over it once its first frame shows, when [wanted]. The slot
 * keeps the cover's [side] and [shape]; the clip is the whole 16:9 frame centred on a ground of the card colour, so
 * nothing is cropped and nothing moves when the clip comes or goes.
 */
@Composable
internal fun CoverOrClip(
    video: VideoSnapshot?,
    wanted: Boolean,
    playback: Playback,
    core: PsytifyCore,
    side: Dp,
    shape: Shape,
    modifier: Modifier = Modifier,
    onClipShown: (Boolean) -> Unit = {},
    cover: @Composable () -> Unit,
) {
    val face = rememberClipFace(video, wanted, core, onClipShown)
    Box(modifier.size(side).clip(shape), contentAlignment = Alignment.Center) {
        cover()
        if (face.playerUp) {
            val seq = face.seq
            Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = face.fade }
                    .background(MaterialTheme.colorScheme.surfaceContainer),
                contentAlignment = Alignment.Center,
            ) {
                if (seq != null) {
                    ClipPlayer(core, seq, playback, onFrame = face.onFrame, onStopped = face.onStopped, Modifier.fillMaxWidth())
                }
            }
        }
    }
}

/**
 * The full-screen lyrics' background: the clip full-bleed (cropped to fill), dissolving in over whatever is behind
 * it (the cover) once its first frame shows, when [wanted]. The scrims go over it as they go over the cover. Nothing
 * is drawn, asked or decoded unless the clip is wanted and on offer.
 */
@Composable
internal fun ClipBackdrop(
    video: VideoSnapshot?,
    wanted: Boolean,
    playback: Playback,
    core: PsytifyCore,
    modifier: Modifier = Modifier,
) {
    val face = rememberClipFace(video, wanted, core) {}
    val seq = face.seq
    if (face.playerUp && seq != null) {
        Box(modifier.fillMaxSize().clipToBounds().graphicsLayer { alpha = face.fade }) {
            ClipPlayer(core, seq, playback, onFrame = face.onFrame, onStopped = face.onStopped, Modifier.fillMaxSize(), crop = true)
        }
    }
}
