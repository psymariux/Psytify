// Psytify. The music video in the place of the lyrics (D-027).
// Changes: new file. The lyrics areas (the stage's lyrics card and the full-screen lyrics) show the track's clip
// instead of the words when the setting «Videoclip al posto del testo» is on, the track has a suitable clip and the
// person has not chosen the lyrics. The cover, the title and the controls stay where they are. The clip plays muted
// and aligned to the core's audio, as the clip always did (see `ClipPlayer`): the audio is still the track's.
package dev.psytify.app.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.lifecycle.compose.LifecycleStartEffect
import dev.psytify.app.core.Playback
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.rust.ClipStatus
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.VideoSnapshot
import dev.psytify.app.ui.m3.MoonShapes

/** The dissolve between the lyrics and the clip. */
private const val SWAP_MS = 300

/**
 * The track has a clip that can take the lyrics' place: the setting is on (otherwise the core says it has none), the
 * server's video is a music video of the track (not a lyric video or an audio upload: `Unsuitable`).
 */
internal fun VideoSnapshot?.offersClip(): Boolean =
    this != null && hasClip && status !is ClipStatus.Unsuitable

/** The clip is the one that did not open: «Riprova» is the control's job. */
internal fun VideoSnapshot?.clipFailed(): Boolean = this?.status is ClipStatus.Failed

/**
 * The lyrics area: [lyrics] normally; the clip, dissolving in over them once its first frame shows, when [wanted]
 * (the area is in front, the clip is on offer and the person chose the video). The core is asked for the clip only
 * while [wanted] and the app is in front, and the player exists only while the clip shows: with the setting off, or
 * the lyrics chosen, nothing is asked, loaded or decoded. Under reduced motion the swap is a cut.
 */
@Composable
internal fun LyricsOrClip(
    video: VideoSnapshot?,
    wanted: Boolean,
    playback: Playback,
    core: PsytifyCore,
    modifier: Modifier = Modifier,
    onClipShown: (Boolean) -> Unit = {},
    lyrics: @Composable () -> Unit,
) {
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
        label = "lyrics-clip",
    )
    val seq = heldSeq
    // Whoever labels the area («Testo» or «Videoclip») follows what is on screen, not what is wanted.
    val visible = on && framed
    LaunchedEffect(visible) { onClipShown(visible) }
    // The player stays for the dissolve back to the lyrics, then goes.
    val playerUp = seq != null && ((on && status is ClipStatus.Ready) || fade > 0f)
    if (!playerUp) {
        framed = false
        if (!on) heldSeq = null
    }
    Box(modifier, contentAlignment = Alignment.Center) {
        if (fade < 1f) {
            Box(Modifier.graphicsLayer { alpha = 1f - fade }) { lyrics() }
        }
        if (playerUp) {
            seq?.let { held ->
                ClipPlayer(
                    core,
                    held,
                    playback,
                    onFrame = { framed = true },
                    onStopped = { framed = false },
                    Modifier
                        .fillMaxWidth()
                        .clip(MoonShapes.Tile)
                        .graphicsLayer { alpha = fade },
                )
            }
        }
    }
}
