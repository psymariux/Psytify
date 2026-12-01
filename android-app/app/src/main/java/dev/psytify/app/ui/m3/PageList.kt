// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/home/SearchScreen.kt (the result list:
// chip row, SongFullWidthItems / PlaylistFullWidthItems / ArtistFullWidthItems, the shimmer while loading
// and the centred empty state).
// Changes: one list for every page the Rust core builds (`PageView` rows), paged through `PageHandle.rows`;
// the rows the reference design has no twin for (downloads in progress, saved files, people, the jam) drawn in the
// same full-width style.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.rust.Art
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PageAction
import dev.psytify.app.rust.PageStatus
import dev.psytify.app.rust.RowPage
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.Tone
import dev.psytify.app.ui.OpenPage
import dev.psytify.app.ui.JamRoomCard
import dev.psytify.app.ui.PersonRow
import dev.psytify.app.rust.RowAction
import dev.psytify.app.rust.RowState
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.Delete
import dev.psytify.app.ui.icon.Download
import dev.psytify.app.ui.icon.Replay
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import dev.psytify.app.ui.icon.ArrowOutward
import dev.psytify.app.ui.icon.History
import dev.psytify.app.ui.icon.SimpIcons
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import dev.psytify.app.rust.Row as PageRow

/** Rows asked of the bridge at a time past the first ones the view carries. */
private const val ROW_PAGE = 100

/**
 * The rows of a core page in the reference design's list style. Every decision stays the core's: a tap goes back
 * as (page version, row) and comes back as what to open. [top] goes before the rows (a screen's own
 * header); [bottom] pads the end for the floating bar.
 */
@Composable
fun M3PageList(
    page: OpenPage,
    onTap: (Tap) -> Unit,
    onMenu: (MenuView) -> Unit,
    modifier: Modifier = Modifier,
    state: LazyListState = rememberLazyListState(),
    bottom: androidx.compose.ui.unit.Dp = BottomBarClearance,
    chipsInHeader: Boolean = false,
    hide: (PageRow) -> Boolean = { false },
    top: (LazyListScope.() -> Unit)? = null,
    jamStart: (@Composable (PageRow.JamStart) -> Unit)? = null,
) {
    val view by page.view.collectAsStateWithLifecycle()
    val shown = view
    val version = shown?.version ?: 0UL
    val more = remember(version) { mutableStateMapOf<Int, RowPage>() }
    val handle = page.handle
    LazyColumn(modifier, state = state, contentPadding = PaddingValues(bottom = bottom)) {
        top?.invoke(this)
        if (shown == null) {
            items(6) { ShimmerSearchItem() }
            return@LazyColumn
        }
        when (val status = shown.status) {
            is PageStatus.Loading -> items(6) { ShimmerSearchItem() }
            is PageStatus.Failed -> item(key = "failed") {
                EmptyState(status.message, button = "Riprova") { onTap(handle.act(version, PageAction.RETRY)) }
            }
            is PageStatus.Empty -> item(key = "empty") { EmptyState(status.message) }
            is PageStatus.Ready -> {}
        }
        val first = shown.rows
        val total = shown.total.toInt()
        items(count = total, key = { index -> first.getOrNull(index)?.rowKey() ?: "row:$version:$index" }) { index ->
            val row = first.getOrNull(index) ?: run {
                val chunk = index / ROW_PAGE
                LaunchedEffect(version, chunk) {
                    if (more[chunk] == null) {
                        val loaded = withContext(Dispatchers.Default) {
                            handle.rows((chunk * ROW_PAGE).toUInt(), ROW_PAGE.toUInt())
                        }
                        if (loaded.version == version) more[chunk] = loaded
                    }
                }
                more[chunk]?.let { loaded -> loaded.rows.getOrNull(index - loaded.offset.toInt()) }
            }
            val at = index.toUInt()
            // The screen draws a leading chip row in its own header (Library).
            if (chipsInHeader && index == 0 && row is PageRow.Chips) return@items
            // A screen that draws some rows its own way (the Library's tiles).
            if (row != null && hide(row)) return@items
            M3Row(
                row,
                onTap = { onTap(handle.tap(version, at)) },
                onChip = { chip -> handle.chip(version, at, chip.toUInt()) },
                onMenu = { handle.menu(version, at)?.let(onMenu) },
                onQueue = { handle.enqueue(version, at) },
                onAction = { action -> onTap(handle.rowAction(version, at, action)) },
                jamStart = jamStart,
            )
        }
    }
}

internal fun PageRow.rowKey(): String = when (this) {
    is PageRow.Heading -> key
    is PageRow.Note -> key
    is PageRow.Track -> key
    is PageRow.Item -> key
    is PageRow.Chips -> key
    is PageRow.Action -> key
    is PageRow.Download -> key
    is PageRow.Saved -> key
    is PageRow.Person -> key
    is PageRow.JamStart -> key
    is PageRow.JamRoom -> key
}

@Composable
private fun M3Row(
    row: PageRow?,
    onTap: () -> Unit,
    onChip: (Int) -> Unit,
    onMenu: () -> Unit,
    onQueue: () -> Unit,
    onAction: (dev.psytify.app.rust.RowAction) -> Unit,
    jamStart: (@Composable (PageRow.JamStart) -> Unit)?,
) {
    when (row) {
        null -> ShimmerSearchItem()
        is PageRow.Heading -> Row(
            Modifier.fillMaxWidth().padding(start = 15.dp, end = 15.dp, top = 16.dp, bottom = 4.dp),
            verticalAlignment = Alignment.Bottom,
        ) {
            Text(
                row.title,
                style = MaterialTheme.typography.headlineMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f).semantics { heading() },
                maxLines = 1,
            )
            if (row.detail.isNotEmpty()) Text(row.detail, style = MaterialTheme.typography.bodySmall)
        }
        is PageRow.Note -> Row(
            Modifier.fillMaxWidth().padding(horizontal = 15.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (row.tone == Tone.WAITING) {
                CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(10.dp))
            }
            Text(
                row.text,
                style = MaterialTheme.typography.bodyMedium,
                color = if (row.tone == Tone.ERROR) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 4,
            )
        }
        is PageRow.Track -> SongFullWidthItems(
            row,
            onClick = onTap,
            onMore = if (row.more) onMenu else null,
            onAddToQueue = if (row.more) onQueue else null,
        )
        is PageRow.Item -> when (val art = row.art) {
            is Art.Search -> SearchHistoryItem(row.title, onTap)
            is Art.Round -> ArtistFullWidthItems(row.title, row.detail, art, onTap)
            else -> PlaylistFullWidthItems(
                row.title,
                row.detail,
                art,
                onTap,
                pinned = art is Art.Liked || art is Art.Downloads,
            )
        }
        is PageRow.Chips -> LazyRow(
            Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = 15.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            itemsIndexed(row.chips) { i, chip ->
                Chip(isSelected = chip.on, text = chip.label, glass = false) { onChip(i) }
            }
        }
        is PageRow.Action -> Box(Modifier.fillMaxWidth().padding(horizontal = 15.dp, vertical = 4.dp)) {
            TextButton(onClick = onTap) { Text(row.label, style = MaterialTheme.typography.labelSmall) }
        }
        is PageRow.Download -> DownloadRow(row, onAction)
        is PageRow.Saved -> SavedRow(row, onTap, onMenu, onAction)
        is PageRow.Person -> PersonRow(row, onTap, onAction)
        is PageRow.JamStart -> jamStart?.invoke(row)
        is PageRow.JamRoom -> JamRoomCard(row, onAction)
    }
}

/** A past search (the reference design's history row): the clock, the text, the arrow that fills the field. */
@Composable
private fun SearchHistoryItem(text: String, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(SimpIcons.History, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f), maxLines = 1)
        Icon(SimpIcons.ArrowOutward, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(20.dp))
    }
}

/** The reference design's centred empty state: the text and, when the core can try again, the button. */
@Composable
fun EmptyState(message: String, button: String? = null, onButton: () -> Unit = {}) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 48.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            message,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        if (button != null) {
            Spacer(Modifier.height(12.dp))
            TextButton(onClick = onButton) { Text(button, style = MaterialTheme.typography.labelSmall) }
        }
    }
}

/** A download of the queue: cover, title, status, the progress bar; Annulla, or Riprova and Togli. */
@Composable
private fun DownloadRow(row: PageRow.Download, onAction: (RowAction) -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(vertical = 10.dp, horizontal = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Spacer(Modifier.width(8.dp))
        ArtThumb(row.art, Modifier.size(48.dp))
        Column(Modifier.weight(1f).padding(start = 12.dp, end = 10.dp)) {
            Text(row.title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, modifier = Modifier.titleMarquee())
            Text(
                row.status,
                style = MaterialTheme.typography.bodySmall,
                color = if (row.failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
            )
            row.steps?.let { lit ->
                Spacer(Modifier.height(6.dp))
                LinearProgressIndicator(
                    progress = { lit.toInt() / 10f },
                    modifier = Modifier.fillMaxWidth().semantics { contentDescription = "${lit.toInt() * 10}%" },
                )
            }
        }
        if (row.failed) {
            RippleIconButton(tint = MaterialTheme.colorScheme.onSurface, imageVector = SimpIcons.Replay, contentDescription = "Riprova") { onAction(RowAction.RETRY) }
            RippleIconButton(tint = MaterialTheme.colorScheme.onSurface, imageVector = SimpIcons.Close, contentDescription = "Togli dall'elenco") { onAction(RowAction.DISMISS) }
        } else {
            RippleIconButton(tint = MaterialTheme.colorScheme.onSurface, imageVector = SimpIcons.Close, contentDescription = "Annulla") { onAction(RowAction.CANCEL) }
        }
    }
}

/** A track on the device: a tap plays the saved tracks from here; «Scarica di nuovo» and «Rimuovi». */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SavedRow(row: PageRow.Saved, onTap: () -> Unit, onMenu: () -> Unit, onAction: (RowAction) -> Unit) {
    val current = row.state == RowState.PLAYING || row.state == RowState.PAUSED
    val onSurface = MaterialTheme.colorScheme.onSurface
    Row(
        Modifier
            .fillMaxWidth()
            .background(if (current) onSurface.copy(alpha = 0.06f) else Color.Transparent)
            .combinedClickable(enabled = row.state != RowState.BUSY, onClick = onTap, onLongClickLabel = "Altro", onLongClick = onMenu)
            .padding(vertical = 6.dp, horizontal = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Spacer(Modifier.width(8.dp))
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (row.state == RowState.PLAYING) AudioPlayingIndicator(Modifier.fillMaxSize()) else ArtThumb(row.art, Modifier.fillMaxSize())
        }
        Column(Modifier.weight(1f).padding(start = 12.dp, end = 10.dp)) {
            Text(row.title, style = MaterialTheme.typography.titleSmall, color = onSurface, maxLines = 1, modifier = Modifier.titleMarquee())
            Text(
                row.detail,
                style = MaterialTheme.typography.bodySmall,
                color = if (row.lost) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
        if (row.lost) {
            RippleIconButton(tint = MaterialTheme.colorScheme.onSurface, imageVector = SimpIcons.Download, contentDescription = "Scarica di nuovo") { onAction(RowAction.DOWNLOAD_AGAIN) }
        }
        RippleIconButton(tint = MaterialTheme.colorScheme.onSurface, imageVector = SimpIcons.Delete, contentDescription = "Rimuovi dal dispositivo") { onAction(RowAction.REMOVE) }
    }
}
