// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/OfflineErrorState.kt (the error card
// with its retry button) and the snackbar host of ui/App.kt (one message at a time over the bottom bar).
// Changes: the core's notices (a short queue, the timer running only while one is shown, errors in the
// error colour) and the core that did not start again.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Notice
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay

/** How long a notice stays, and how many wait behind it (older ones go). */
private const val NOTICE_MS = 3_500L
private const val WAITING = 3

/** The core's notices, one at a time, as a snackbar. The timer runs only while a notice is on screen. */
@Composable
fun Notices(modifier: Modifier = Modifier) {
    var shown by remember { mutableStateOf<Notice?>(null) }
    val queue = remember { Channel<Notice>(WAITING, onBufferOverflow = BufferOverflow.DROP_OLDEST) }
    LaunchedEffect(Unit) { CoreHub.notices.collect { queue.trySend(it) } }
    LaunchedEffect(Unit) {
        for (notice in queue) {
            shown = notice
            delay(NOTICE_MS)
            shown = null
        }
    }
    val notice = shown ?: return
    Snackbar(
        modifier
            .padding(horizontal = 12.dp, vertical = 8.dp)
            .semantics { liveRegion = if (notice.error) LiveRegionMode.Assertive else LiveRegionMode.Polite },
        shape = RoundedCornerShape(PsytifyNoticeRadius),
        containerColor = MaterialTheme.colorScheme.inverseSurface,
    ) {
        Text(
            notice.text,
            style = MaterialTheme.typography.bodyMedium,
            color = if (notice.error) MaterialTheme.colorScheme.errorContainer else MaterialTheme.colorScheme.inverseOnSurface,
            maxLines = 3,
        )
    }
}

private val PsytifyNoticeRadius = 12.dp

/** The core did not start again after a stop: why, and «Riprova». */
@Composable
fun CoreProblem(reason: String, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    ElevatedCard(
        modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
        shape = RoundedCornerShape(12.dp),
        colors = CardDefaults.elevatedCardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
    ) {
        Column(Modifier.padding(16.dp)) {
            Column(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Assertive }) {
                Text("Psytify non è ripartito", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onErrorContainer)
                Spacer(Modifier.height(4.dp))
                Text(reason, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onErrorContainer, maxLines = 3)
            }
            Spacer(Modifier.height(12.dp))
            FilledTonalButton(onClick = onRetry) { Text("Riprova", style = MaterialTheme.typography.bodyMedium) }
        }
    }
}
