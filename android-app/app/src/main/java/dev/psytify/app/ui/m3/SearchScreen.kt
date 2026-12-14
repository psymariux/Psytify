// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/other/SearchScreen.kt (the floating
// SearchBar with SearchBarDefaults.InputField, its rotating placeholder and back / clear icons, the
// header block over the empty page, the results scrolling under the bar).
// Changes: the results, chips and history rows are the core's search page (one request number per key
// in the core, 300 ms wait); the bar's blur is the flat fallback; no song recognition or mood grid.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.rust.Row as PageRow
import dev.psytify.app.rust.importablePlaylist
import dev.psytify.app.rust.playableVideo
import dev.psytify.app.rust.searchExploreGenres
import dev.psytify.app.ui.icon.PlaylistAdd

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SearchBar
import androidx.compose.material3.SearchBarDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.Tap
import dev.psytify.app.ui.OpenPage
import dev.psytify.app.ui.icon.ArrowBackIosNew
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.Search
import dev.psytify.app.ui.icon.SimpIcons
import kotlinx.coroutines.delay

/** The placeholders the empty field cycles through. */
private val PLACEHOLDERS = listOf("Cerca brani", "Cerca artisti", "Cerca album", "Cerca playlist")
private const val PLACEHOLDER_MS = 3000L

/**
 * Cerca: the floating search bar, and under it the page the core builds for the text (results with
 * their chips, or past searches). Every change of the text goes to the core.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SearchScreen(
    page: OpenPage,
    query: String,
    onQuery: (String) -> Unit,
    onTap: (Tap) -> Unit,
    onMenu: (MenuView) -> Unit,
    onImport: (String) -> Unit,
    onPlayVideo: (String) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val focus = LocalFocusManager.current
    val focusRequester = remember { FocusRequester() }
    val list = rememberLazyListState()
    val view by page.view.collectAsStateWithLifecycle()
    val chips = view?.rows?.firstOrNull() as? PageRow.Chips
    val genres = remember { searchExploreGenres() }
    var barHeightPx by remember { mutableIntStateOf(0) }
    val atTop by remember { derivedStateOf { list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0 } }
    var placeholder by remember { mutableIntStateOf(0) }
    val still = LocalReduceMotion.current
    LaunchedEffect(query.isEmpty(), still) {
        while (query.isEmpty() && !still) {
            delay(PLACEHOLDER_MS)
            placeholder = (placeholder + 1) % PLACEHOLDERS.size
        }
    }
    Box(modifier) {
        M3PageList(
            page,
            onTap = { tap ->
                if (tap is Tap.Search) focus.clearFocus()
                onTap(tap)
            },
            onMenu = onMenu,
            modifier = Modifier.fillMaxSize(),
            state = list,
            chipsInHeader = true,
            hideEmpty = query.isEmpty(),
            top = {
                item(key = "search-bar-space") { Spacer(Modifier.height(with(density) { barHeightPx.toDp() })) }
                // A pasted playlist link: the import comes before the results, as on the desktop.
                if (query.length > 8 && playableVideo(query)) {
                    item(key = "search-play-video") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    focus.clearFocus()
                                    onPlayVideo(query.trim())
                                }
                                .padding(vertical = PsytifyLayout.S2, horizontal = PhoneGutter),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            PinnedTile(SimpIcons.PlayArrow, MaterialTheme.colorScheme.primary, Modifier.size(52.dp))
                            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2)) {
                                Text("Riproduci da YouTube", style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                                Text("Il video del link parte subito", style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
                            }
                        }
                    }
                }
                val service = if (query.length > 8) importablePlaylist(query) else null
                if (service != null) {
                    item(key = "search-import") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    focus.clearFocus()
                                    onImport(query.trim())
                                }
                                .padding(vertical = PsytifyLayout.S2, horizontal = PhoneGutter),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            PinnedTile(SimpIcons.PlaylistAdd, MaterialTheme.colorScheme.primary, Modifier.size(52.dp))
                            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2)) {
                                Text("Importa questa playlist", style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                                Text("Playlist di $service • diventa una tua playlist", style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
                            }
                        }
                    }
                }
                if (query.isEmpty()) {
                    item(key = "search-explore") {
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .padding(horizontal = PhoneGutter)
                                .padding(top = PsytifyLayout.S4, bottom = PsytifyLayout.S2),
                        ) {
                            SectionTitle("Esplora")
                            Spacer(Modifier.height(PsytifyLayout.S3))
                            Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                                genres.chunked(2).forEach { pair ->
                                    Row(
                                        Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
                                    ) {
                                        pair.forEach { genre ->
                                            ExploreGenreCard(
                                                genre = genre,
                                                modifier = Modifier.weight(1f),
                                                onClick = {
                                                    focus.clearFocus()
                                                    onQuery(genre)
                                                },
                                            )
                                        }
                                        if (pair.size == 1) {
                                            Spacer(Modifier.weight(1f))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        )
        Box(Modifier.fillMaxWidth().onGloballyPositioned { barHeightPx = it.size.height }) {
            AnimatedVisibility(
                visible = !atTop,
                modifier = Modifier.matchParentSize(),
                enter = fadeIn(tween(300)),
                exit = fadeOut(tween(300)),
                label = "search_bar_scrim",
            ) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background.copy(alpha = 0.95f)))
            }
            Column(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.statusBars).padding(top = PsytifyLayout.S4, bottom = PsytifyLayout.S2)) {
                Text(
                    "Cerca",
                    style = PsytifyText.PAGE_TITLE,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(horizontal = PhoneGutter).padding(bottom = PsytifyLayout.S3).semantics { heading() },
                )
                SearchBar(
                    inputField = {
                        SearchBarDefaults.InputField(
                            query = query,
                            onQueryChange = onQuery,
                            onSearch = {
                                focus.clearFocus()
                                if (query.length > 8 && playableVideo(query)) onPlayVideo(query.trim())
                            },
                            expanded = false,
                            onExpandedChange = {},
                            placeholder = {
                                AnimatedContent(
                                    targetState = placeholder,
                                    transitionSpec = {
                                        (fadeIn(tween(500)) + slideInVertically { it })
                                            .togetherWith(fadeOut(tween(500)) + slideOutVertically { -it })
                                    },
                                    label = "placeholder_animation",
                                ) { index ->
                                    Text(PLACEHOLDERS[index], style = PsytifyText.BODY, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                }
                            },
                            leadingIcon = {
                                val showBack = query.isNotEmpty()
                                Crossfade(showBack, modifier = Modifier.size(48.dp), animationSpec = tween(200), label = "search_back_icon") { back ->
                                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                        if (back) {
                                            IconButton(onClick = {
                                                onQuery("")
                                                focus.clearFocus()
                                                onClose()
                                            }) {
                                                Icon(SimpIcons.ArrowBackIosNew, contentDescription = "Indietro")
                                            }
                                        } else {
                                            Icon(SimpIcons.Search, contentDescription = null)
                                        }
                                    }
                                }
                            },
                            trailingIcon = {
                                if (query.isNotEmpty()) {
                                    IconButton(modifier = Modifier.clip(CircleShape), onClick = { onQuery("") }) {
                                        Icon(SimpIcons.Close, contentDescription = "Cancella la ricerca")
                                    }
                                }
                            },
                        )
                    },
                    expanded = false,
                    onExpandedChange = {},
                    modifier = Modifier.fillMaxWidth().focusRequester(focusRequester).padding(horizontal = PhoneGutter),
                    shape = MoonShapes.Pill,
                    colors = SearchBarDefaults.colors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                    windowInsets = WindowInsets(0),
                    content = {},
                )
                if (query.isNotEmpty() && chips != null) {
                    val version = view?.version ?: 0UL
                    LazyRow(
                        Modifier.fillMaxWidth().padding(top = PsytifyLayout.S2),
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
}

@Composable
private fun ExploreGenreCard(genre: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier
            .clip(MoonShapes.Tile)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .clickable(onClick = onClick)
            .padding(horizontal = PsytifyLayout.S4, vertical = PsytifyLayout.S3 + 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary))
        Text(genre, style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
    }
}
