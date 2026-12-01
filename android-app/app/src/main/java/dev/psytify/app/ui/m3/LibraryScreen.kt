// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/library/LibraryScreen.kt (the top bar
// with the account picture, the chip row under it, the list scrolling under both, onScrolling for the
// folding bar).
// Changes: the content is the core's library page (filters, «Brani che ti piacciono», downloads,
// playlists, albums, artists) drawn as the reference design's full-width rows; the action is «Nuova playlist»
// instead of Listen Together, with «Importa playlist» beside it; the bar's blur is the flat fallback.
// The tiles on top are from ui/component/LibraryTilingBox.kt (the wide Favorite card, the row of two
// cards under it), with an icon in place of the fanned artwork.
package dev.psytify.app.ui.m3

import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.vector.ImageVector
import dev.psytify.app.design.PsytifyM3Colors
import dev.psytify.app.rust.Art
import dev.psytify.app.ui.icon.Download
import dev.psytify.app.ui.icon.DownloadForOffline
import dev.psytify.app.ui.icon.Favorite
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
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.AccountState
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
    val pageGlass = rememberPageGlass()
    Box(modifier) {
        M3PageList(
            page,
            onTap,
            onMenu,
            Modifier.fillMaxSize().pageSource(pageGlass),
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
        OverPage(pageGlass) { Column(
            Modifier
                .then(if (atTop) Modifier else Modifier.glass(RectangleShape, MaterialTheme.colorScheme.background.copy(alpha = 0.95f), GlassLook.Frosted))
                .onGloballyPositioned { headerHeightPx = it.size.height },
        ) {
            TopAppBar(
                title = { Text("Libreria", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onBackground) },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Color.Transparent),
                navigationIcon = {
                    val avatar = account?.avatarUrl
                    if (account?.state == AccountState.SIGNED_IN && !avatar.isNullOrEmpty()) {
                        AccountAvatar(avatar, 26.dp, null, Modifier.padding(horizontal = 12.dp))
                    }
                },
                actions = {
                    var create by remember { mutableStateOf(false) }
                    Box {
                        IconButton(onClick = { create = true }) {
                            Icon(SimpIcons.Add, contentDescription = "Crea", tint = MaterialTheme.colorScheme.onBackground)
                        }
                        DropdownMenu(expanded = create, onDismissRequest = { create = false }) {
                            DropdownMenuItem(
                                text = { Text("Nuova playlist", style = MaterialTheme.typography.labelSmall) },
                                leadingIcon = { Icon(SimpIcons.PlaylistAdd, contentDescription = null) },
                                onClick = {
                                    create = false
                                    view?.let { shown -> onTap(page.handle.act(shown.version, PageAction.NEW_PLAYLIST)) }
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Importa playlist", style = MaterialTheme.typography.labelSmall) },
                                leadingIcon = { Icon(SimpIcons.Download, contentDescription = null) },
                                onClick = {
                                    create = false
                                    onImport()
                                },
                            )
                        }
                    }
                },
            )
            if (chips != null) {
                val version = view?.version ?: 0UL
                LazyRow(
                    Modifier.fillMaxWidth().padding(bottom = 8.dp),
                    contentPadding = PaddingValues(horizontal = 15.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    itemsIndexed(chips.chips) { i, chip ->
                        Chip(isSelected = chip.on, text = chip.label) { page.handle.chip(version, 0u, i.toUInt()) }
                    }
                }
            }
        } }
    }
}

/** The pinned entries the tiles draw: «Brani che ti piacciono» and «Scaricati». */
private fun PageRow.isTile(): Boolean = this is PageRow.Item && (art is Art.Liked || art is Art.Downloads)

/**
 * The reference design's library tiles: «Brani che ti piacciono» as the wide card, then «Scaricati» and «Importa
 * playlist» side by side. A tap opens the entry as its row would.
 */
@Composable
private fun LibraryTilingBox(tiles: List<IndexedValue<PageRow>>, onOpen: (Int) -> Unit, onImport: () -> Unit) {
    val container = MaterialTheme.colorScheme.surfaceContainer
    val liked = tiles.firstOrNull { (it.value as? PageRow.Item)?.art is Art.Liked }
    val downloads = tiles.firstOrNull { (it.value as? PageRow.Item)?.art is Art.Downloads }
    Column(Modifier.fillMaxWidth().padding(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        liked?.let { (index, row) ->
            val item = row as PageRow.Item
            Card(
                onClick = { onOpen(index) },
                modifier = Modifier.fillMaxWidth().height(132.dp),
                shape = RoundedCornerShape(16.dp),
                colors = CardDefaults.cardColors(containerColor = container),
            ) {
                Row(Modifier.padding(horizontal = 16.dp).height(132.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f).padding(end = 14.dp)) {
                        Text(item.title, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                        Text(item.detail.replace(" · ", " • "), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 2.dp))
                    }
                    PinnedTile(SimpIcons.Favorite, PsytifyM3Colors.FAVORITE, Modifier.size(88.dp))
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            downloads?.let { (index, row) ->
                val item = row as PageRow.Item
                SmallTile(item.title, item.detail.replace(" · ", " • "), SimpIcons.DownloadForOffline, MaterialTheme.colorScheme.primary, Modifier.weight(1f)) { onOpen(index) }
            }
            SmallTile("Importa playlist", "Da un link", SimpIcons.PlaylistAdd, MaterialTheme.colorScheme.onSurface, Modifier.weight(1f), onImport)
        }
    }
}

@Composable
private fun SmallTile(title: String, detail: String, icon: ImageVector, tint: Color, modifier: Modifier, onClick: () -> Unit) {
    Card(
        onClick = onClick,
        modifier = modifier.height(132.dp),
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(Modifier.padding(16.dp).fillMaxSize()) {
            PinnedTile(icon, tint, Modifier.size(48.dp))
            Spacer(Modifier.weight(1f))
            Text(title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
            Text(detail, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
        }
    }
}
