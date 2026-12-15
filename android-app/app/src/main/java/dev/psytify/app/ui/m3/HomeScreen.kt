// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/home/HomeScreen.kt (HomeScreen: the
// artwork glow behind the first shelf, the Spotify header with HomeAccountButton / AccountAvatar and the
// chip strip, pull to refresh, the shimmer; QuickPicks) and ui/component/HomeItem.kt (a cover shelf).
// Changes: the shelves are the core's `HomeSnapshot` (a tap goes back as version, shelf, tile); the
// Moonlit layout of D-017 (a hero release, «Riprendi» tiles from the listens, plain shelves) replaces the
// glow, the chips and the Quick picks grid; the account menu opens Psytify's profile and settings.
package dev.psytify.app.ui.m3

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyShape
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.design.PsytifyTiming
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.HomeSnapshot
import dev.psytify.app.rust.HomeStatus
import dev.psytify.app.rust.Shelf
import dev.psytify.app.rust.ShelfKind
import dev.psytify.app.rust.Tile
import dev.psytify.app.ui.icon.ArrowForwardIos
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.PsytifyMark
import dev.psytify.app.ui.icon.Settings
import dev.psytify.app.ui.LocalIntroDock
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.introDock
import java.time.LocalTime
import kotlinx.coroutines.launch

/** The side of the hero cover on a phone (D-017: big, never the whole width). */
private val HeroCover = 264.dp

/** Past this many characters the hero title steps down from display to the page-title size. */
private const val LONG_TITLE = 28

/** The side of a «Riprendi» tile and of a shelf tile. */
private val ResumeTile = 168.dp
private val ShelfTile = 144.dp

/**
 * The Home (Balanced; the Moonlit direction of D-017), airy and open on the background: the mark and the
 * account on top, the newest release as a hero (a big cover with its own soft light, the display title, the
 * artist and a mono line, the pill «Ascolta» and a round button), «Riprendi» as large tiles from the last
 * listens, then every other shelf under a plain title. No chips, no numbered headings, no grid of rows.
 * A tap goes back to the core as (Home version, shelf, tile): what it plays or opens is its decision.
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
    val isScrollingUp by scrollState.isScrollingUp()
    val atTop by remember { derivedStateOf { scrollState.firstVisibleItemIndex == 0 && scrollState.firstVisibleItemScrollOffset < 24 } }
    LaunchedEffect(scrollState) {
        snapshotFlow { scrollState.firstVisibleItemIndex }.collect {
            onScrolling(if (it <= 2) true else isScrollingUp)
        }
    }
    val status = home?.status ?: HomeStatus.Loading
    val shelves = home?.shelves.orEmpty()
    val version = home?.version ?: 0UL
    var refreshing by remember { mutableStateOf(false) }
    LaunchedEffect(home?.version, status) { if (status != HomeStatus.Loading) refreshing = false }
    // The hero is the newest release (the first tile of the first shelf that is neither the listens nor the mixes).
    val heroShelf = shelves.indexOfFirst { it.kind != ShelfKind.LISTENED && it.kind != ShelfKind.MIXES && it.tiles.isNotEmpty() }
    val resumeShelf = shelves.indexOfFirst { it.kind == ShelfKind.LISTENED && it.tiles.isNotEmpty() }
    // «Creati per te» (D-037) comes right after «Riprendi», before the other shelves.
    val mixShelf = shelves.indexOfFirst { it.kind == ShelfKind.MIXES && it.tiles.isNotEmpty() }
    val others = shelves.indices.filter { it != resumeShelf && it != mixShelf }

    Box(modifier.background(MaterialTheme.colorScheme.background)) {
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                onRetry()
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            LazyColumn(
                state = scrollState,
                contentPadding = PaddingValues(bottom = BottomBarClearance),
                modifier = Modifier.fillMaxSize(),
            ) {
                item(key = "top-space") { Spacer(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(HomeTopBarHeight)) }
                // The DJ and Wrapped entries (ListeningKit.kt): their own composable, nothing of the shelves.
                item(key = "listening-entries") { HomeListeningEntries() }
                when {
                    status is HomeStatus.Failed && shelves.isEmpty() -> item(key = "failed") {
                        EmptyState(status.message, button = "Riprova", onButton = onRetry)
                    }
                    status is HomeStatus.Empty && shelves.isEmpty() -> item(key = "empty") { EmptyState(status.message) }
                    shelves.isEmpty() -> item(key = "loading") { HomeShimmer() }
                }
                if (heroShelf >= 0) {
                    val shelf = shelves[heroShelf]
                    item(key = "hero") {
                        HomeHero(
                            // «Nuova uscita» only when the core says the release is really new (it comes with its original date).
                            kicker = shelf.tiles[0].badge ?: shelf.title,
                            tile = shelf.tiles[0],
                            onOpen = { onTile(version, heroShelf, 0) },
                            onMore = if (shelf.tiles.size > 1) {
                                { scope.launch { scrollState.animateScrollToItem(shelfItem(others, heroShelf, resumeShelf >= 0, mixShelf >= 0)) } }
                            } else {
                                null
                            },
                        )
                    }
                }
                if (resumeShelf >= 0) {
                    val shelf = shelves[resumeShelf]
                    item(key = "resume") {
                        Resume(shelf, playingTitle) { tile -> onTile(version, resumeShelf, tile) }
                    }
                }
                if (mixShelf >= 0) {
                    item(key = "mixes") {
                        MixShelf(shelves[mixShelf]) { tile -> onTile(version, mixShelf, tile) }
                    }
                }
                others.forEach { index ->
                    val shelf = shelves[index]
                    // The hero's shelf goes on from its second release.
                    val skip = if (index == heroShelf) 1 else 0
                    if (shelf.tiles.size > skip) {
                        item(key = "shelf:${shelf.kind.name}") {
                            HomeShelf(shelf, skip) { tile -> onTile(version, index, tile) }
                        }
                    }
                }
            }
        }
        // The top row: the mark and the account. On the background at the top; once the page scrolls under
        // it, a soft fade of the background keeps it readable (no bar, no rule).
        val page = MaterialTheme.colorScheme.background
        val scrim by animateColorAsState(if (atTop) page.copy(alpha = 0f) else page.copy(alpha = 0.92f), tween(PsytifyTiming.COMPONENT_MS), label = "homeTop")
        Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(0.7f to scrim, 1f to scrim.copy(alpha = 0f)))) {
            Spacer(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.statusBars))
            Row(
                Modifier.fillMaxWidth().height(HomeTopBarHeight).padding(start = PhoneGutter, end = PhoneGutter - 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(SimpIcons.PsytifyMark, contentDescription = null, tint = MaterialTheme.colorScheme.onSurface, modifier = Modifier.size(26.dp).introDock(LocalIntroDock.current))
                Spacer(Modifier.width(PsytifyLayout.S2))
                Text("Psytify", style = PsytifyText.SECTION_TITLE, color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f))
                HomeAccountButton(onProfile, onSettings)
            }
        }
    }
}

/** The top row's height. */
private val HomeTopBarHeight = 64.dp

/** The list item of shelf [index] among [others], after the top space, the listening entries, the hero, «Riprendi» and «Creati per te». */
private fun shelfItem(others: List<Int>, index: Int, resume: Boolean, mixes: Boolean): Int =
    3 + (if (resume) 1 else 0) + (if (mixes) 1 else 0) + others.indexOf(index)

/**
 * The hero: the cover at `HERO`, flat (no light or shadow around it, D-019), the mono kicker,
 * the display title, the artist and the kind, the pill and a round button.
 */
@Composable
private fun HomeHero(kicker: String, tile: Tile, onOpen: () -> Unit, onMore: (() -> Unit)?) {
    val colors = MaterialTheme.colorScheme
    // «Album · Marea Kuroi»: the kind and the artist.
    val parts = tile.subtitle.split(" · ", limit = 2)
    val kind = if (parts.size == 2) parts[0] else null
    val artist = parts.last()
    Column(Modifier.fillMaxWidth().padding(horizontal = PhoneGutter).padding(top = PsytifyLayout.S2, bottom = PsytifyLayout.S6)) {
        Box(Modifier.size(HeroCover)) {
            Artwork(
                tile.coverUrl,
                Modifier.fillMaxSize().clip(MoonShapes.Hero).clickable(onClickLabel = "Apri", onClick = onOpen),
                shape = MoonShapes.Hero,
                large = true,
                contentDescription = tile.title,
            )
        }
        Spacer(Modifier.height(PsytifyLayout.S5))
        MonoMeta(kicker, color = colors.primary)
        Spacer(Modifier.height(PsytifyLayout.S2))
        // Under the cover, on the gutter as the kicker and the artist; a long title takes the page-title step
        // (as the page heroes do) so that it stays within three lines instead of being cut at two.
        Text(
            tile.title,
            style = if (tile.title.length > LONG_TITLE) PsytifyText.PAGE_TITLE else PsytifyText.DISPLAY,
            color = colors.onSurface,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading() },
        )
        Spacer(Modifier.height(PsytifyLayout.S2))
        Text(artist, style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Medium), color = colors.onSurface, maxLines = 1)
        if (kind != null) {
            Spacer(Modifier.height(PsytifyLayout.S1))
            MonoMeta(kind)
        }
        Spacer(Modifier.height(PsytifyLayout.S5))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3)) {
            PillButton("Ascolta", onClick = onOpen, icon = SimpIcons.PlayArrow)
            if (onMore != null) RoundIconButton(SimpIcons.ArrowForwardIos, "Altre uscite", onMore, iconSize = PsytifyLayout.ICON_SMALL)
        }
    }
}

/** «Riprendi»: the last listens as large tiles at `TILE`, the title and a mono line under each. */
@Composable
private fun Resume(shelf: Shelf, playingTitle: String?, onTile: (Int) -> Unit) {
    Column(Modifier.padding(bottom = PsytifyLayout.S6)) {
        SectionTitle("Riprendi", Modifier.padding(horizontal = PhoneGutter))
        Spacer(Modifier.height(PsytifyLayout.S3))
        LazyRow(
            contentPadding = PaddingValues(horizontal = PhoneGutter),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
        ) {
            itemsIndexed(shelf.tiles, key = { _, tile -> tile.key }) { index, tile ->
                CoverTile(
                    title = tile.title,
                    meta = tile.subtitle,
                    coverUrl = tile.coverUrl,
                    side = ResumeTile,
                    playing = playingTitle != null && playingTitle == tile.title,
                    onClick = { onTile(index) },
                )
            }
        }
    }
}

/** A shelf: its plain title, then its tiles in a row (from [skip]). */
@Composable
private fun HomeShelf(shelf: Shelf, skip: Int, onTile: (Int) -> Unit) {
    Column(Modifier.padding(bottom = PsytifyLayout.S6)) {
        SectionTitle(shelf.title, Modifier.padding(horizontal = PhoneGutter))
        Spacer(Modifier.height(PsytifyLayout.S3))
        LazyRow(
            contentPadding = PaddingValues(horizontal = PhoneGutter),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
        ) {
            itemsIndexed(shelf.tiles.drop(skip), key = { _, tile -> tile.key }) { index, tile ->
                CoverTile(
                    title = tile.title,
                    meta = tile.subtitle,
                    coverUrl = tile.coverUrl,
                    side = ShelfTile,
                    onClick = { onTile(index + skip) },
                )
            }
        }
    }
}

/**
 * A tile: the square cover at `TILE` (round for a person), the title (`track-title`) and a mono line; the
 * playing one has the bars over its cover.
 */
@Composable
fun CoverTile(
    title: String,
    meta: String,
    coverUrl: String?,
    side: Dp,
    onClick: () -> Unit,
    round: Boolean = false,
    playing: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    Column(
        Modifier
            .width(side)
            // The touch area's lower corners stay small and clear of the text, so no letter is clipped.
            .clip(RoundedCornerShape(PsytifyShape.TILE, PsytifyShape.TILE, PsytifyShape.S, PsytifyShape.S))
            .clickable(onClick = onClick)
            .padding(bottom = PsytifyLayout.S2)
            .semantics(mergeDescendants = true) { if (playing) stateDescription = "in riproduzione" },
    ) {
        Box(Modifier.size(side)) {
            Artwork(coverUrl, Modifier.fillMaxSize(), shape = if (round) CircleShape else MoonShapes.Tile)
            if (playing) {
                Box(Modifier.fillMaxSize().background(colors.scrim.copy(alpha = 0.45f), MoonShapes.Tile), contentAlignment = Alignment.Center) {
                    AudioPlayingIndicator(Modifier.size(side / 3))
                }
            }
        }
        Spacer(Modifier.height(PsytifyLayout.S2))
        Text(title, style = PsytifyText.TRACK_TITLE, color = colors.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(2.dp))
        MonoMeta(meta)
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
