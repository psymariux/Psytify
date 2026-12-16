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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import dev.psytify.app.ui.icon.ArrowOutward
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.draw.clip
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.ui.icon.History
import dev.psytify.app.ui.icon.MoreVert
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
    hideEmpty: Boolean = false,
    hide: (PageRow) -> Boolean = { false },
    top: (LazyListScope.() -> Unit)? = null,
    jamStart: (@Composable (PageRow.JamStart) -> Unit)? = null,
) {
    val view by page.view.collectAsStateWithLifecycle()
    val shown = view
    val version = shown?.version ?: 0UL
    // The rows past the first ones, by chunk. Kept across versions: a page republished (a track started, a
    // like, a download's progress) keeps showing its loaded rows until the new ones arrive, instead of
    // emptying and refilling them (the list flickered).
    val more = remember(page) { mutableStateMapOf<Int, RowPage>() }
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
            is PageStatus.Empty -> if (!hideEmpty) {
                item(key = "empty") { EmptyState(status.message) }
            }
            is PageStatus.Ready -> {}
        }
        val first = shown.rows
        val total = shown.total.toInt()
        val topArtistStart = first.indexOfFirst { it is PageRow.Heading && it.key == "h:top" }
        val topArtistEnd = if (topArtistStart < 0) {
            -1
        } else {
            var end = topArtistStart + 1
            while (end < first.size && (first[end] as? PageRow.Item)?.key?.startsWith("artist:") == true) {
                end++
            }
            end
        }
        items(count = total, key = { index -> first.getOrNull(index)?.rowKey() ?: "row:$index" }) { index ->
            val row = first.getOrNull(index) ?: run {
                val chunk = index / ROW_PAGE
                LaunchedEffect(version, chunk) {
                    if (more[chunk]?.version != version) {
                        val loaded = withContext(Dispatchers.Default) {
                            handle.rows((chunk * ROW_PAGE).toUInt(), ROW_PAGE.toUInt())
                        }
                        if (loaded.version == version) more[chunk] = loaded
                    }
                }
                more[chunk]?.let { loaded -> loaded.rows.getOrNull(index - loaded.offset.toInt()) }
            }
            val at = index.toUInt()
            // The screen draws a leading chip row in its own header (Library, Search).
            if (chipsInHeader && index == 0 && row is PageRow.Chips) return@items
            // Consecutive top artists under «h:top» are drawn as a horizontal circular artist shelf.
            if (topArtistStart >= 0 && index in (topArtistStart + 1) until topArtistEnd) return@items
            // A screen that draws some rows its own way (the Library's tiles).
            if (row != null && hide(row)) return@items
            if (index == topArtistStart && row is PageRow.Heading && topArtistEnd > topArtistStart + 1) {
                Column {
                    HeadingRow(row, onClearHistory = null)
                    TopArtistsShelf(
                        items = (topArtistStart + 1 until topArtistEnd).mapNotNull { i ->
                            (first.getOrNull(i) as? PageRow.Item)?.let { i to it }
                        },
                        onTap = { artistIdx -> onTap(handle.tap(version, artistIdx.toUInt())) },
                    )
                }
            } else {
                M3Row(
                    row,
                    onTap = { onTap(handle.tap(version, at)) },
                    onChip = { chip -> handle.chip(version, at, chip.toUInt()) },
                    onMenu = { handle.menu(version, at)?.let(onMenu) },
                    onQueue = { handle.enqueue(version, at) },
                    onAction = { action -> onTap(handle.rowAction(version, at, action)) },
                    onClearHistory = if (row is PageRow.Heading && row.key == "h:history") {
                        { onTap(handle.act(version, PageAction.CLEAR_HISTORY)) }
                    } else {
                        null
                    },
                    jamStart = jamStart,
                )
            }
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
private fun HeadingRow(row: PageRow.Heading, onClearHistory: (() -> Unit)?) {
    Row(
        Modifier.fillMaxWidth().padding(start = PhoneGutter, end = PhoneGutter, top = PsytifyLayout.S5, bottom = PsytifyLayout.S2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SectionTitle(
            row.title,
            Modifier.weight(1f),
            action = if (onClearHistory != null) "Cancella" else null,
            onAction = onClearHistory ?: {},
        )
        if (row.detail.isNotEmpty() && onClearHistory == null) MonoMeta(row.detail)
    }
}

@Composable
private fun TopArtistsShelf(
    items: List<Pair<Int, PageRow.Item>>,
    onTap: (Int) -> Unit,
) {
    LazyRow(
        Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = PhoneGutter, vertical = PsytifyLayout.S2),
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        items(items, key = { (_, item) -> item.key }) { (index, item) ->
            Column(
                Modifier
                    .width(108.dp)
                    .clip(MoonShapes.Tile)
                    .clickable { onTap(index) }
                    .padding(vertical = PsytifyLayout.S2, horizontal = PsytifyLayout.S1),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                ArtThumb(item.art, Modifier.size(96.dp))
                Spacer(Modifier.height(PsytifyLayout.S2))
                Text(
                    item.title,
                    style = PsytifyText.TRACK_TITLE,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                )
                if (item.detail.isNotEmpty()) {
                    Text(
                        item.detail,
                        style = PsytifyText.METADATA,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        textAlign = TextAlign.Center,
                    )
                }
            }
        }
    }
}

@Composable
private fun BestMatchItemRow(row: PageRow.Item, onTap: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = PsytifyLayout.S3, vertical = PsytifyLayout.S1)
            .clip(MoonShapes.Tile)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .clickable(onClick = onTap)
            .padding(horizontal = PsytifyLayout.S3, vertical = PsytifyLayout.S3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ArtThumb(row.art, Modifier.size(64.dp))
        Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2)) {
            Text(
                row.title,
                style = PsytifyText.SECTION_TITLE,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (row.detail.isNotEmpty()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    row.detail,
                    style = PsytifyText.SECONDARY_BODY,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun M3Row(
    row: PageRow?,
    onTap: () -> Unit,
    onChip: (Int) -> Unit,
    onMenu: () -> Unit,
    onQueue: () -> Unit,
    onAction: (dev.psytify.app.rust.RowAction) -> Unit,
    onClearHistory: (() -> Unit)?,
    jamStart: (@Composable (PageRow.JamStart) -> Unit)?,
) {
    when (row) {
        null -> ShimmerSearchItem()
        is PageRow.Heading -> HeadingRow(row, onClearHistory)
        is PageRow.Note -> Row(
            Modifier.fillMaxWidth().padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (row.tone == Tone.WAITING) {
                CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(10.dp))
            }
            Text(
                row.text,
                style = PsytifyText.SECONDARY_BODY,
                color = if (row.tone == Tone.ERROR) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 4,
            )
        }
        is PageRow.Track -> SongFullWidthItems(
            row,
            onClick = onTap,
            onMore = if (row.more) onMenu else null,
            onAddToQueue = if (row.more) onQueue else null,
            highlight = row.key.startsWith("best:"),
        )
        is PageRow.Item -> when {
            row.art is Art.Search -> SearchHistoryItem(row.title, onTap, onDismiss = { onAction(RowAction.DISMISS) })
            row.key.startsWith("best:") -> BestMatchItemRow(row, onTap)
            row.art is Art.Round -> ArtistFullWidthItems(row.title, row.detail, row.art, onTap)
            else -> {
                val isPlaylist = row.key.startsWith("playlist:")
                PlaylistFullWidthItems(
                    row.title,
                    row.detail,
                    row.art,
                    onTap,
                    pinned = row.art is Art.Liked || row.art is Art.Downloads,
                    onLongClick = if (isPlaylist) onMenu else null,
                    rightView = if (isPlaylist) {
                        {
                            RippleIconButton(
                                SimpIcons.MoreVert,
                                contentDescription = "Altro",
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                onClick = onMenu,
                            )
                        }
                    } else {
                        null
                    },
                )
            }
        }
        is PageRow.Chips -> LazyRow(
            Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = PhoneGutter, vertical = PsytifyLayout.S1),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
        ) {
            itemsIndexed(row.chips) { i, chip ->
                Chip(isSelected = chip.on, text = chip.label) { onChip(i) }
            }
        }
        is PageRow.Action -> Box(Modifier.fillMaxWidth().padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S2)) {
            PillButton(row.label, onClick = onTap, filled = false)
        }
        is PageRow.Download -> DownloadRow(row, onAction)
        is PageRow.Saved -> SavedRow(row, onTap, onMenu, onAction)
        is PageRow.Person -> PersonRow(row, onTap, onAction)
        is PageRow.JamStart -> jamStart?.invoke(row)
        is PageRow.JamRoom -> JamRoomCard(row, onAction)
    }
}

/** A past search (the reference design's history row): the clock, the text, and a clear button. */
@Composable
private fun SearchHistoryItem(text: String, onClick: () -> Unit, onDismiss: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = PsytifyLayout.ROW)
            .clickable(onClick = onClick)
            .padding(start = PhoneGutter, end = PsytifyLayout.S2, top = PsytifyLayout.S1, bottom = PsytifyLayout.S1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(SimpIcons.History, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON + 2.dp))
        Spacer(Modifier.width(PsytifyLayout.S4))
        Text(text, style = PsytifyText.BODY, color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f), maxLines = 1)
        RippleIconButton(
            imageVector = SimpIcons.Close,
            contentDescription = "Rimuovi dalla cronologia",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            onClick = onDismiss,
        )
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
            style = PsytifyText.BODY,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        if (button != null) {
            Spacer(Modifier.height(PsytifyLayout.S4))
            PillButton(button, onClick = onButton, filled = false)
        }
    }
}

/** A download of the queue: cover, title, status, the progress bar; Annulla, or Riprova and Togli. */
@Composable
private fun DownloadRow(row: PageRow.Download, onAction: (RowAction) -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(vertical = PsytifyLayout.S2, horizontal = PhoneGutter),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ArtThumb(row.art, Modifier.size(48.dp))
        Column(Modifier.weight(1f).padding(start = 12.dp, end = 10.dp)) {
            Text(row.title, style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, modifier = Modifier.titleMarquee())
            Text(
                row.status,
                style = PsytifyText.SECONDARY_BODY,
                color = if (row.failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
            )
            row.steps?.let { lit ->
                Spacer(Modifier.height(6.dp))
                ThinProgress(lit.toInt() / 10f, Modifier.semantics { contentDescription = "${lit.toInt() * 10}%" })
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
            .padding(horizontal = PsytifyLayout.S3)
            .clip(MoonShapes.Tile)
            .background(if (current) onSurface.copy(alpha = 0.06f) else Color.Transparent)
            .combinedClickable(enabled = row.state != RowState.BUSY, onClick = onTap, onLongClickLabel = "Altro", onLongClick = onMenu)
            .padding(vertical = PsytifyLayout.S1 + 2.dp, horizontal = PsytifyLayout.S3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (row.state == RowState.PLAYING) AudioPlayingIndicator(Modifier.fillMaxSize()) else ArtThumb(row.art, Modifier.fillMaxSize())
        }
        Column(Modifier.weight(1f).padding(start = 12.dp, end = 10.dp)) {
            Text(row.title, style = PsytifyText.TRACK_TITLE, color = onSurface, maxLines = 1, modifier = Modifier.titleMarquee())
            Text(
                row.detail,
                style = PsytifyText.SECONDARY_BODY,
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
