// Psytify, the position the progress lines draw.
// Changes: new file. The core does not publish the position while a track runs: it is the published one plus the
// time since it arrived (`Playback.positionMs`). Drawn on a 250 ms tick that moves the line in steps and, when the
// core re-anchors the clock after a drift, jumps it. This follows the display's frames while the track plays and
// eases a re-anchor away with the core's own rule (`smoothPositionUs`, the desktop's too), and holds still when
// paused. Reduced motion changes nothing here: a progress line that moves is information, not decoration.

package dev.psytify.app.ui.m3

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import dev.psytify.app.core.Playback
import dev.psytify.app.rust.smoothPositionUs
import kotlin.math.abs

/** A gap between the drawn position and the core's beyond which the line lands at once (a seek, a new track). */
private const val SNAP_MS = 750L

/**
 * The position to draw now, in milliseconds. While the track runs it is recomposed at every frame; paused, stopped
 * or off screen (the caller leaves the composition) nothing runs. A seek or a new track lands on its position in
 * the same frame, never a frame late.
 */
@Composable
fun rememberPlaybackPosition(playback: Playback): State<Long> {
    val shownUs = remember { mutableLongStateOf(playback.positionMs() * 1000) }
    LaunchedEffect(playback) {
        if (!playback.snapshot.running) {
            shownUs.longValue = playback.positionMs() * 1000
            return@LaunchedEffect
        }
        var last = withFrameNanos { it }
        while (true) {
            val frame = withFrameNanos { it }
            val target = playback.positionMs(SystemClock.elapsedRealtime()) * 1000
            shownUs.longValue = smoothPositionUs(
                shownUs.longValue.toULong(),
                target.toULong(),
                ((frame - last) / 1000).toULong(),
                true,
            ).toLong()
            last = frame
        }
    }
    return remember(playback) {
        derivedStateOf {
            val target = playback.positionMs()
            val shown = shownUs.longValue / 1000
            // Until the effect has run for a new snapshot, the old position must not show for a frame.
            val position = if (!playback.snapshot.running || abs(shown - target) > SNAP_MS) target else shown
            val duration = playback.snapshot.track?.durationMs?.toLong() ?: return@derivedStateOf position
            position.coerceIn(0, duration)
        }
    }
}
