// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/home/HomeScreen.kt (HomeScreen: the
// artwork glow behind the first shelf, the Spotify header with HomeAccountButton / AccountAvatar and the
// chip strip, pull to refresh, the shimmer; QuickPicks) and ui/component/HomeItem.kt (a cover shelf).
// Changes: the shelves are the core's `HomeSnapshot` (a tap goes back as version, shelf, tile); the
// «Ascoltati» shelf is the Quick picks grid, the rest are cover shelves; the chips jump to a shelf
// (Psytify has no moods); the header's blur is the reference design's flat fallback; the account menu opens
// Psytify's profile and settings.
package dev.psytify.app.ui.m3

import androidx.compose.ui.graphics.RectangleShape
import dev.psytify.app.design.LocalUiStyle
import dev.psytify.app.rust.StyleChoice
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.LocalIsDarkTheme
import dev.psytify.app.design.argbColor
import dev.psytify.app.design.artworkTintsApp
import dev.psytify.app.design.rememberArtworkTheme
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.HomeSnapshot
import dev.psytify.app.rust.HomeStatus
import dev.psytify.app.rust.Shelf
import dev.psytify.app.rust.ShelfKind
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.Settings
import dev.psytify.app.ui.icon.SimpIcons
import java.time.LocalTime
import kotlinx.coroutines.launch

/** How far the first shelf's glow runs on below it. */
private val HomeGlowOverflow = 140.dp

/**
 * The Home: the core's shelves under the glow of the first cover, the avatar and chips on top. A tap
 * goes back to the core as (Home version, shelf, tile): what it plays or opens is its decision.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    home: HomeSnapshot?,
    playingTitle: String?,
    onTile: (version: ULong, shelf: Int, tile: Int) -> Unit,
    onRetry: () -> Unit,
    onProfile: () -> Unit,
    onSettings: () -> Unit,
    onScrolling: (onTop: Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val scrollState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    var topAppBarHeightPx by remember { mutableIntStateOf(0) }
    val atTop by remember { derivedStateOf { scrollState.firstVisibleItemIndex == 0 && scrollState.firstVisibleItemScrollOffset == 0 } }
    val isScrollingUp by scrollState.isScrollingUp()
    LaunchedEffect(scrollState) {
        snapshotFlow { scrollState.firstVisibleItemIndex }.collect {
            onScrolling(if (it <= 1) true else isScrollingUp)
        }
    }
    val status = home?.status ?: HomeStatus.Loading
    val shelves = home?.shelves.orEmpty()
    val version = home?.version ?: 0UL
    val pageBackground = MaterialTheme.colorScheme.background
    val dark = LocalIsDarkTheme.current
    val firstCover = shelves.firstOrNull()?.tiles?.firstOrNull()?.coverUrl
    val theme = rememberArtworkTheme(firstCover)
    // The core computes the reference design's glow (dominant colour, darkened or whitened) once per cover.
    val amoled = LocalUiStyle.current == StyleChoice.AMOLED
    val glow = theme?.takeIf { !amoled }?.let { if (dark) it.glowDark else it.glowLight }?.let(::argbColor)
        ?: if (!amoled && !artworkTintsApp()) MaterialTheme.colorScheme.primaryContainer else pageBackground
    val animatedColor by animateColorAsState(glow, tween(500), label = "homeGlow")
    var refreshing by remember { mutableStateOf(false) }
    LaunchedEffect(home?.version, status) { if (status != HomeStatus.Loading) refreshing = false }

    val pageGlass = rememberPageGlass()
    Box(modifier) {
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                onRetry()
            },
            modifier = Modifier.fillMaxSize().pageSource(pageGlass),
        ) {
            when {
                status is HomeStatus.Failed && shelves.isEmpty() -> Column(Modifier.fillMaxSize().padding(top = with(density) { topAppBarHeightPx.toDp() })) {
                    EmptyState(status.message, button = "Riprova", onButton = onRetry)
                }
                status is HomeStatus.Empty && shelves.isEmpty() -> Column(Modifier.fillMaxSize().padding(top = with(density) { topAppBarHeightPx.toDp() })) {
                    EmptyState(status.message)
                }
                shelves.isEmpty() -> Column(Modifier.fillMaxSize().padding(top = with(density) { topAppBarHeightPx.toDp() } + 8.dp)) {
                    HomeShimmer()
                }
                else -> LazyColumn(
                    state = scrollState,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    contentPadding = PaddingValues(bottom = BottomBarClearance),
                ) {
                    itemsIndexed(shelves, key = { _, shelf -> shelf.kind.name }) { index, shelf ->
                        Box {
                            if (index == 0) {
                                Box(
                                    Modifier
                                        .matchParentSize()
                                        .layout { measurable, constraints ->
                                            val height = constraints.maxHeight + HomeGlowOverflow.roundToPx()
                                            val placeable = measurable.measure(constraints.copy(minHeight = height, maxHeight = height))
                                            layout(constraints.maxWidth, constraints.maxHeight) { placeable.place(0, 0) }
                                        }
                                        .angledGradientBackground(listOf(animatedColor, pageBackground), 25f),
                                ) {
                                    Box(
                                        Modifier
                                            .fillMaxWidth()
                                            .fillMaxHeight(0.6f)
                                            .align(Alignment.BottomCenter)
                                            .background(artworkScrimBrush(pageBackground)),
                                    )
                                }
                            }
                            Column(Modifier.padding(horizontal = 15.dp)) {
                                if (index == 0) Spacer(Modifier.height(with(density) { topAppBarHeightPx.toDp() } + 8.dp))
                                if (shelf.kind == ShelfKind.LISTENED) {
                                    QuickPicks(shelf, playingTitle) { tile -> onTile(version, index, tile) }
                                } else {
                                    HomeItem(shelf) { tile -> onTile(version, index, tile) }
                                }
                            }
                        }
                    }
                }
            }
        }
        // The avatar and the chips on one row. On the glow at the top; once the page scrolls under
        // it, the page colour fades in behind it (the reference design blurs there; this is its flat fallback).
        AnimatedContent(
            targetState = atTop,
            transitionSpec = { fadeIn(tween(300)).togetherWith(fadeOut(tween(300))) },
            label = "homeHeader",
        ) { top ->
            OverPage(pageGlass) { Column(
                Modifier
                    .then(if (top) Modifier else Modifier.glass(RectangleShape, pageBackground.copy(alpha = 0.95f), GlassLook.Frosted))
                    .onGloballyPositioned { topAppBarHeightPx = it.size.height },
            ) {
                Spacer(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.statusBars))
                Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.padding(start = 16.dp, end = 8.dp)) {
                        HomeAccountButton(onProfile, onSettings)
                    }
                    LazyRow(
                        Modifier.weight(1f).fillMaxHeight(),
                        contentPadding = PaddingValues(end = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        item(key = "all") {
                            Chip(isSelected = true, text = "Tutto") { scope.launch { scrollState.animateScrollToItem(0) } }
                        }
                        itemsIndexed(shelves, key = { _, shelf -> "chip:${shelf.kind.name}" }) { index, shelf ->
                            Chip(isSelected = false, text = shelf.title) { scope.launch { scrollState.animateScrollToItem(index) } }
                        }
                    }
                }
            } }
        }
    }
}

/** The avatar: a tap opens the account menu (who, the greeting, Profile and Settings, or «Accedi»). */
@Composable
private fun HomeAccountButton(onProfile: () -> Unit, onSettings: () -> Unit) {
    val account by CoreHub.account.collectAsStateWithLifecycle()
    var menuOpen by remember { mutableStateOf(false) }
    val signedIn = account?.state == AccountState.SIGNED_IN
    val displayName = if (signedIn) account?.name ?: account?.handle?.let { "@$it" } ?: "Profilo" else "Ospite"
    val greeting = remember {
        when (LocalTime.now().hour) {
            in 6..12 -> "Buongiorno"
            in 13..17 -> "Buon pomeriggio"
            in 18..23 -> "Buonasera"
            else -> "Buonanotte"
        }
    }
    Box {
        AccountAvatar(
            avatarUrl = account?.avatarUrl.takeIf { signedIn },
            size = 44.dp,
            contentDescription = "Account, $displayName",
            modifier = Modifier.clickable { menuOpen = true },
        )
        DropdownMenu(
            expanded = menuOpen,
            onDismissRequest = { menuOpen = false },
            modifier = Modifier.widthIn(max = 280.dp).fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
        ) {
            Row(
                Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                AccountAvatar(account?.avatarUrl.takeIf { signedIn }, 40.dp, null)
                Column {
                    Text(displayName, style = MaterialTheme.typography.titleSmall, maxLines = 1)
                    Text(greeting, style = MaterialTheme.typography.bodySmall)
                }
            }
            DropdownMenuItem(
                text = { Text("Profilo", style = MaterialTheme.typography.bodyMedium) },
                leadingIcon = { Icon(SimpIcons.Person, contentDescription = null) },
                onClick = {
                    menuOpen = false
                    onProfile()
                },
            )
            DropdownMenuItem(
                text = { Text("Impostazioni", style = MaterialTheme.typography.bodyMedium) },
                leadingIcon = { Icon(SimpIcons.Settings, contentDescription = null) },
                onClick = {
                    menuOpen = false
                    onSettings()
                },
            )
            if (!signedIn && account?.state != AccountState.UNAVAILABLE) {
                Button(
                    onClick = {
                        menuOpen = false
                        onProfile()
                    },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
                ) {
                    Text("Accedi a Psytify")
                }
            }
        }
    }
}

@Composable
fun AccountAvatar(avatarUrl: String?, size: Dp, contentDescription: String?, modifier: Modifier = Modifier) {
    val avatar = Modifier.size(size).clip(CircleShape).then(modifier)
    if (!avatarUrl.isNullOrBlank()) {
        Artwork(avatarUrl, avatar, shape = CircleShape, contentDescription = contentDescription)
    } else {
        Box(avatar.background(MaterialTheme.colorScheme.surfaceContainerHighest), contentAlignment = Alignment.Center) {
            Icon(
                SimpIcons.Person,
                contentDescription = contentDescription,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(size * 0.6f),
            )
        }
    }
}

/** The four-row grid of tracks, snapping a column at a time, under its kicker and title. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun QuickPicks(shelf: Shelf, playingTitle: String?, onTile: (Int) -> Unit) {
    val gridState = rememberLazyGridState()
    val fling = rememberSnapFlingBehavior(gridState, SnapPosition.Start)
    BoxWithConstraints {
        val width = maxWidth
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Ripartiamo da qui", style = MaterialTheme.typography.bodySmall)
                    Text(
                        shelf.title,
                        style = MaterialTheme.typography.headlineMedium,
                        color = MaterialTheme.colorScheme.onBackground,
                        maxLines = 1,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            LazyHorizontalGrid(
                rows = GridCells.Fixed(4),
                modifier = Modifier.height(224.dp),
                state = gridState,
                flingBehavior = fling,
            ) {
                itemsIndexed(shelf.tiles, key = { _, tile -> tile.key }) { index, tile ->
                    QuickPicksItem(
                        title = tile.title,
                        artist = tile.subtitle,
                        coverUrl = tile.coverUrl,
                        width = width,
                        playing = playingTitle != null && playingTitle == tile.title,
                        onClick = { onTile(index) },
                    )
                }
            }
        }
    }
}

/** A cover shelf: the section header, then the cards in a row. */
@Composable
private fun HomeItem(shelf: Shelf, onTile: (Int) -> Unit) {
    Column {
        HomeSectionHeader(title = shelf.title)
        LazyRow(Modifier.padding(top = 4.dp)) {
            itemsIndexed(shelf.tiles, key = { _, tile -> tile.key }) { index, tile ->
                HomeItemContentPlaylist(
                    title = tile.title,
                    subtitle = tile.subtitle,
                    coverUrl = tile.coverUrl,
                    onClick = { onTile(index) },
                )
            }
        }
    }
}
