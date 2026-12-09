// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/library/LibraryScreen.kt (the top bar
// with the account picture, the chip row under it, the list scrolling under both, onScrolling for the
// folding bar).
// Changes: the content is the core's library page (filters, «Brani che ti piacciono», downloads,
// playlists, albums, artists) drawn as the reference design's full-width rows; the action is «Nuova playlist»
// instead of Listen Together, with «Importa playlist» beside it; the bar's blur is the flat fallback.
// The pinned entries on top were the reference design's tiles (ui/component/LibraryTilingBox.kt); they are
// Psytify's Moonlit soft rows now (D-017), under a plain title and filter pills.
package dev.psytify.app.ui.m3

import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.Alignment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.ui.icon.Download
import dev.psytify.app.ui.icon.PlaylistAdd

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.Art
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PageAction
import dev.psytify.app.rust.Tap
import dev.psytify.app.ui.OpenPage
import dev.psytify.app.ui.icon.Add
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.rust.Row as PageRow

/** Libreria: the top bar and the filter chips over the core's library rows. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryScreen(
    page: OpenPage,
    onTap: (Tap) -> Unit,
    onMenu: (MenuView) -> Unit,
    onImport: () -> Unit,
    onScrolling: (onTop: Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val view by page.view.collectAsStateWithLifecycle()
    val account by CoreHub.account.collectAsStateWithLifecycle()
    val density = LocalDensity.current
    val list = rememberLazyListState()
    var headerHeightPx by remember { mutableIntStateOf(0) }
    val isScrollingUp by list.isScrollingUp()
    LaunchedEffect(list) {
        snapshotFlow { list.firstVisibleItemIndex }.collect { onScrolling(if (it <= 1) true else isScrollingUp) }
    }
    val atTop by remember { derivedStateOf { list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0 } }
    val chips = view?.rows?.firstOrNull() as? PageRow.Chips
    Box(modifier) {
        M3PageList(
            page,
            onTap,
            onMenu,
            Modifier.fillMaxSize(),
            state = list,
            chipsInHeader = true,
            hide = { row -> row.isTile() },
            top = {
                item(key = "library-header-space") { Spacer(Modifier.height(with(density) { headerHeightPx.toDp() })) }
                val shown = view
                if (shown != null) {
                    val tiles = shown.rows.withIndex().filter { it.value.isTile() }
                    if (tiles.isNotEmpty()) {
                        item(key = "library-tiles") {
                            LibraryTilingBox(tiles, onOpen = { index -> onTap(page.handle.tap(shown.version, index.toUInt())) }, onImport = onImport)
                        }
                    }
                }
            },
        )
        Column(
            Modifier
                .then(if (atTop) Modifier else Modifier.background(MaterialTheme.colorScheme.background.copy(alpha = 0.95f)))
                .onGloballyPositioned { headerHeightPx = it.size.height },
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .windowInsetsPadding(WindowInsets.statusBars)
                    .padding(start = PhoneGutter, end = PhoneGutter - 2.dp, top = PsytifyLayout.S4, bottom = PsytifyLayout.S3),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val avatar = account?.avatarUrl
                if (account?.state == AccountState.SIGNED_IN && !avatar.isNullOrEmpty()) {
                    AccountAvatar(avatar, 28.dp, null, Modifier.padding(end = PsytifyLayout.S3))
                }
                Text(
                    "Libreria",
                    style = PsytifyText.PAGE_TITLE,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f).semantics { heading() },
                )
                var create by remember { mutableStateOf(false) }
                Box {
                    RoundIconButton(SimpIcons.Add, "Crea", { create = true })
                    DropdownMenu(expanded = create, onDismissRequest = { create = false }, shape = MoonShapes.Tile) {
                        DropdownMenuItem(
                            text = { Text("Nuova playlist", style = PsytifyText.BODY) },
                            leadingIcon = { Icon(SimpIcons.PlaylistAdd, contentDescription = null) },
                            onClick = {
                                create = false
                                view?.let { shown -> onTap(page.handle.act(shown.version, PageAction.NEW_PLAYLIST)) }
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Importa playlist", style = PsytifyText.BODY) },
                            leadingIcon = { Icon(SimpIcons.Download, contentDescription = null) },
                            onClick = {
                                create = false
                                onImport()
                            },
                        )
                    }
                }
            }
            if (chips != null) {
                val version = view?.version ?: 0UL
                LazyRow(
                    Modifier.fillMaxWidth().padding(bottom = PsytifyLayout.S2),
                    contentPadding = PaddingValues(horizontal = PhoneGutter),
                    horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
                ) {
                    itemsIndexed(chips.chips) { i, chip ->
                        Chip(isSelected = chip.on, text = chip.label) { page.handle.chip(version, 0u, i.toUInt()) }
                    }
                }
            }
        }
    }
}

/** The pinned entries the tiles draw: «Brani che ti piacciono» and «Scaricati». */
private fun PageRow.isTile(): Boolean = this is PageRow.Item && (art is Art.Liked || art is Art.Downloads)

/**
 * The pinned entries on top of the library, as soft rows like the others (no cards): «Brani che ti piacciono»,
 * «Scaricati» and «Importa playlist». A tap opens the entry as its row would.
 */
@Composable
private fun LibraryTilingBox(tiles: List<IndexedValue<PageRow>>, onOpen: (Int) -> Unit, onImport: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = PsytifyLayout.S2)) {
        tiles.forEach { (index, row) ->
            val item = row as PageRow.Item
            PlaylistFullWidthItems(item.title, item.detail, item.art, onClick = { onOpen(index) })
        }
        Row(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = PsytifyLayout.S3)
                .clip(MoonShapes.Tile)
                .clickable(onClick = onImport)
                .padding(vertical = PsytifyLayout.S1 + 2.dp, horizontal = PsytifyLayout.S3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            PinnedTile(SimpIcons.PlaylistAdd, MaterialTheme.colorScheme.onSurface, Modifier.size(52.dp))
            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3)) {
                Text("Importa playlist", style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                Text("Da un link di Spotify, YouTube e altri", style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
            }
        }
        Spacer(Modifier.height(PsytifyLayout.S4))
    }
}
