// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/other/SearchScreen.kt (the floating
// SearchBar with SearchBarDefaults.InputField, its rotating placeholder and back / clear icons, the
// header block over the empty page, the results scrolling under the bar).
// Changes: the results, chips and history rows are the core's search page (one request number per key
// in the core, 300 ms wait); the bar's blur is the flat fallback; visual genre/mood artwork cards,
// embedded Spotify/YouTube link detection, and Simple Icons brand marks.
package dev.psytify.app.ui.m3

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
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.ArtworkShape
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyPalette
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.design.argbColor
import dev.psytify.app.design.rememberArtworkTheme
import dev.psytify.app.rust.ExploreGenreTile
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.Row as PageRow
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.artworkSwatch
import dev.psytify.app.rust.extractImportablePlaylist
import dev.psytify.app.rust.searchExploreGenres
import dev.psytify.app.rust.sharedVideoLink
import dev.psytify.app.ui.OpenPage
import dev.psytify.app.ui.icon.Album
import dev.psytify.app.ui.icon.ArrowBackIosNew
import dev.psytify.app.ui.icon.AvTimer
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.GraphicEq
import dev.psytify.app.ui.icon.Groups
import dev.psytify.app.ui.icon.Headphones
import dev.psytify.app.ui.icon.Insights
import dev.psytify.app.ui.icon.Lyrics
import dev.psytify.app.ui.icon.MusicNote
import dev.psytify.app.ui.icon.PlaylistAdd
import dev.psytify.app.ui.icon.Search
import dev.psytify.app.ui.icon.Sensors
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.Spotify
import dev.psytify.app.ui.icon.TrendingUp
import dev.psytify.app.ui.icon.YouTube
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
    onOpenLink: (String) -> Unit = {},
) {
    val density = LocalDensity.current
    val focus = LocalFocusManager.current
    val focusRequester = remember { FocusRequester() }
    val list = rememberLazyListState()
    val view by page.view.collectAsStateWithLifecycle()
    val home by CoreHub.home.collectAsStateWithLifecycle()
    val chips = view?.rows?.firstOrNull() as? PageRow.Chips
    // The tiles are read from the core's snapshot; the page's version moves when their covers arrive.
    val genres = remember(home?.version, view?.version) {
        CoreHub.core?.searchExploreGenreTiles() ?: fallbackExploreTiles()
    }
    val videoUrl = remember(query) { sharedVideoLink(query) }
    val playlistLink = remember(query) { extractImportablePlaylist(query) }
    // A link of the share site (or psytify://): it opens in the app, a collab invite after a confirmation.
    val shareLink = remember(query) { CoreHub.core?.isShareLink(query) == true }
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
            hideEmpty = query.isEmpty() || videoUrl != null || playlistLink != null || shareLink,
            top = {
                item(key = "search-bar-space") { Spacer(Modifier.height(with(density) { barHeightPx.toDp() })) }
                // A pasted Spotify or YouTube link: the action card appears immediately, as on the desktop.
                if (videoUrl != null) {
                    item(key = "search-play-video") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    focus.clearFocus()
                                    onPlayVideo(videoUrl)
                                }
                                .padding(vertical = PsytifyLayout.S2, horizontal = PhoneGutter),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            PinnedTile(SimpIcons.YouTube, MaterialTheme.colorScheme.onSurface, Modifier.size(52.dp))
                            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2)) {
                                Text("Riproduci da YouTube", style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                                Text("Il video del link parte subito", style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
                            }
                        }
                    }
                }
                if (shareLink) {
                    item(key = "search-open-link") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    focus.clearFocus()
                                    onOpenLink(query.trim())
                                }
                                .padding(vertical = PsytifyLayout.S2, horizontal = PhoneGutter),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            PinnedTile(SimpIcons.Groups, MaterialTheme.colorScheme.onSurface, Modifier.size(52.dp))
                            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2)) {
                                Text("Apri in Psytify", style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                                Text("Il link si apre qui, senza browser", style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
                            }
                        }
                    }
                }
                if (playlistLink != null) {
                    item(key = "search-import") {
                        val icon = playlistBrandIcon(playlistLink.service)
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    focus.clearFocus()
                                    onImport(playlistLink.url)
                                }
                                .padding(vertical = PsytifyLayout.S2, horizontal = PhoneGutter),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            PinnedTile(icon, MaterialTheme.colorScheme.onSurface, Modifier.size(52.dp))
                            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2)) {
                                Text("Importa questa playlist", style = PsytifyText.TRACK_TITLE, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
                                Text("Playlist di ${playlistLink.service} • diventa una tua playlist", style = PsytifyText.SECONDARY_BODY, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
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
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                                SectionTitle("Esplora generi e mood")
                            }
                            Spacer(Modifier.height(PsytifyLayout.S3))
                            Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                                genres.chunked(2).forEach { pair ->
                                    Row(
                                        Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
                                    ) {
                                        pair.forEach { genre ->
                                            ExploreGenreCard(
                                                tile = genre,
                                                modifier = Modifier.weight(1f),
                                                onClick = {
                                                    focus.clearFocus()
                                                    // The cover was found with this query: search the same words.
                                                    onQuery(genre.searchQuery)
                                                },
                                            )
                                        }
                                        if (pair.size == 1) {
                                            Spacer(Modifier.weight(1f))
                                        }
                                    }
                                }
                            }
                            Spacer(Modifier.height(PsytifyLayout.S4))
                            Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                                LinkHintCard(
                                    title = "Link playlist Spotify o YouTube",
                                    detail = "Incolla l'URL per importare i brani in una playlist",
                                    icons = listOf(SimpIcons.Spotify, SimpIcons.YouTube),
                                )
                                LinkHintCard(
                                    title = "Link video YouTube",
                                    detail = "Incolla l'URL di un video per riprodurlo subito",
                                    icons = listOf(SimpIcons.YouTube),
                                )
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
                                if (videoUrl != null) onPlayVideo(videoUrl)
                                else if (playlistLink != null) onImport(playlistLink.url)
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

private fun playlistBrandIcon(service: String): ImageVector = when (service) {
    "Spotify" -> SimpIcons.Spotify
    "YouTube", "YouTube Music" -> SimpIcons.YouTube
    else -> SimpIcons.PlaylistAdd
}

private fun genreFallbackIcon(title: String): ImageVector = when (title) {
    "Hip-Hop" -> SimpIcons.GraphicEq
    "Rock" -> SimpIcons.MusicNote
    "Pop" -> SimpIcons.TrendingUp
    "Elettronica" -> SimpIcons.Sensors
    "Indie" -> SimpIcons.Album
    "Jazz" -> SimpIcons.Headphones
    "Classica" -> SimpIcons.Lyrics
    "Italiano" -> SimpIcons.FavoriteBorder
    "Lo-Fi" -> SimpIcons.AvTimer
    "J-Pop" -> SimpIcons.Insights
    else -> SimpIcons.MusicNote
}

private fun fallbackExploreTiles(): List<ExploreGenreTile> =
    searchExploreGenres().mapIndexed { ix, title ->
        ExploreGenreTile(
            num = "%02d".format(ix + 1),
            title = title,
            subtitle = "",
            searchQuery = title,
            coverUrl = null,
        )
    }

@Composable
private fun LinkHintCard(title: String, detail: String, icons: List<ImageVector>) {
    val scheme = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .clip(MoonShapes.Tile)
            .background(scheme.surfaceContainerHigh.copy(alpha = 0.7f))
            .border(1.dp, scheme.outlineVariant, MoonShapes.Tile)
            .padding(horizontal = PsytifyLayout.S4, vertical = PsytifyLayout.S3),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            icons.forEach { icon ->
                Icon(icon, contentDescription = null, tint = scheme.onSurface, modifier = Modifier.size(22.dp))
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = PsytifyText.SECONDARY_BODY, color = scheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (detail.isNotBlank()) {
                Text(detail, style = PsytifyText.METADATA, color = scheme.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
private fun ExploreGenreCard(tile: ExploreGenreTile, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val theme = rememberArtworkTheme(tile.coverUrl)
    val swatch = remember(theme) { theme?.let(::artworkSwatch) }
    val field = swatch?.let { argbColor(it.field) } ?: scheme.surfaceContainerHigh
    val borderColor = swatch?.let { argbColor(it.bright).copy(alpha = 0.24f) } ?: scheme.outlineVariant
    val numColor = swatch?.let { argbColor(it.bright) } ?: scheme.onSurfaceVariant
    val titleColor = if (swatch != null) PsytifyPalette.TEXT_PRIMARY else scheme.onSurface
    val subtitleColor = swatch?.let { argbColor(it.subtitle) } ?: scheme.onSurfaceVariant
    val hasArt = tile.coverUrl != null

    Box(
        modifier
            .height(108.dp)
            .clip(MoonShapes.Tile)
            .background(field)
            .border(1.dp, borderColor, MoonShapes.Tile)
            .clickable(onClick = onClick)
            .padding(PsytifyLayout.S3),
    ) {
        if (hasArt) {
            Artwork(
                url = tile.coverUrl,
                modifier = Modifier
                    .size(64.dp)
                    .align(Alignment.BottomEnd)
                    .offset(x = 12.dp, y = 10.dp)
                    .graphicsLayer { rotationZ = 20f }
                    .shadow(6.dp, ArtworkShape),
                shape = ArtworkShape,
            )
        } else {
            Box(
                Modifier
                    .size(32.dp)
                    .align(Alignment.TopEnd)
                    .clip(CircleShape)
                    .background(scheme.onSurface.copy(alpha = 0.06f)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(genreFallbackIcon(tile.title), contentDescription = null, tint = scheme.onSurfaceVariant, modifier = Modifier.size(16.dp))
            }
        }
        Column(
            Modifier
                .align(Alignment.TopStart)
                .fillMaxHeight()
                .padding(end = if (hasArt) 56.dp else 36.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            MonoMeta(tile.num, color = numColor)
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    tile.title,
                    style = PsytifyText.SECTION_TITLE,
                    fontWeight = FontWeight.SemiBold,
                    color = titleColor,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (tile.subtitle.isNotBlank()) {
                    Text(
                        tile.subtitle,
                        style = PsytifyText.METADATA,
                        color = subtitleColor,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
