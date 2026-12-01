// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/other/PlaylistScreen.kt and AlbumScreen.kt
// (the header: the artwork's colour fading into the page, the centred artwork, title, subtitle, the year
// and kind line, the row of round actions; the top bar that shows the title once the header scrolls away).
// Changes: one screen for every object page the Rust core builds (album, artist, playlist, external
// source, profile, downloads); the buttons come from the core's `Header`; no liquid glass (flat fallback).
package dev.psytify.app.ui

import dev.psytify.app.design.LocalUiStyle
import dev.psytify.app.rust.StyleChoice
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.design.argbColor
import dev.psytify.app.design.artworkTintsApp
import dev.psytify.app.design.rememberArtworkTheme
import dev.psytify.app.rust.Art
import dev.psytify.app.rust.Header
import dev.psytify.app.rust.HeaderButton
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PageAction
import dev.psytify.app.rust.PageHandle
import dev.psytify.app.rust.PageListener
import dev.psytify.app.rust.PageView
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.Route
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.Row as PageRow
import dev.psytify.app.ui.icon.Add
import dev.psytify.app.ui.icon.ArrowBackIosNew
import dev.psytify.app.ui.icon.CheckCircle
import dev.psytify.app.ui.icon.Delete
import dev.psytify.app.ui.icon.DownloadForOffline
import dev.psytify.app.ui.icon.Edit
import dev.psytify.app.ui.icon.Favorite
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.Logout
import dev.psytify.app.ui.icon.PlayCircle
import dev.psytify.app.ui.icon.Refresh
import dev.psytify.app.ui.icon.Sensors
import dev.psytify.app.ui.icon.Shuffle
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.m3.ArtThumb
import dev.psytify.app.ui.m3.BottomBarClearance
import dev.psytify.app.ui.m3.M3PageList
import dev.psytify.app.ui.m3.titleMarquee
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** An open page of the core: its latest view as a flow. Closing it closes the page in the bridge. */
class OpenPage(core: PsytifyCore, route: Route) : PageListener {
    private val state = MutableStateFlow<PageView?>(null)
    val view: StateFlow<PageView?> = state.asStateFlow()
    val handle: PageHandle = core.openPage(route, this)

    override fun pageChanged(page: PageView) {
        state.value = page
    }

    fun close() = handle.close()
}

/** Opens the page at `route` while this is composed. */
@Composable
fun rememberPage(core: PsytifyCore, route: Route): OpenPage {
    val page = remember(core, route) { OpenPage(core, route) }
    DisposableEffect(page) { onDispose { page.close() } }
    return page
}

/**
 * A page the core built (`PageView`): the reference design's playlist header, then the rows. Every decision is the
 * core's: a tap goes back as (page version, row) and comes back as what to open, if anything. With
 * [onBack] the back arrow floats over the header and the title bar appears once it scrolls away.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PageScreen(
    page: OpenPage,
    onTap: (Tap) -> Unit,
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    onMenu: (MenuView) -> Unit = {},
    top: (LazyListScope.() -> Unit)? = null,
    jamStart: (@Composable (PageRow.JamStart) -> Unit)? = null,
    corner: (@Composable () -> Unit)? = null,
) {
    val view by page.view.collectAsStateWithLifecycle()
    val shown = view
    val header = shown?.header
    val list = rememberLazyListState()
    val scrolled by remember { derivedStateOf { list.firstVisibleItemIndex > 0 } }
    val act = { action: PageAction -> onTap(page.handle.act(shown?.version ?: 0UL, action)) }
    Box(modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        M3PageList(
            page,
            onTap,
            onMenu,
            Modifier.fillMaxSize(),
            state = list,
            bottom = BottomBarClearance,
            jamStart = jamStart,
            top = {
                if (header != null) {
                    item(key = "header") { PageHeader(header, back = onBack != null, onAction = act) }
                } else if (onBack != null) {
                    item(key = "bar-space") { Spacer(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(64.dp)) }
                } else {
                    item(key = "status-space") { Spacer(Modifier.windowInsetsPadding(WindowInsets.statusBars)) }
                }
                top?.invoke(this)
            },
        )
        if (corner != null) {
            Box(Modifier.align(Alignment.TopEnd).windowInsetsPadding(WindowInsets.statusBars).padding(4.dp)) { corner() }
        }
        if (onBack != null) {
            val barShown = scrolled || header == null
            Box(Modifier.windowInsetsPadding(WindowInsets.statusBars)) {
                AnimatedVisibility(barShown, enter = fadeIn(), exit = fadeOut()) {
                    TopAppBar(
                        title = {
                            Text(
                                shown?.header?.title ?: shown?.title.orEmpty(),
                                style = MaterialTheme.typography.titleMedium,
                                maxLines = 1,
                                modifier = Modifier.titleMarquee(),
                            )
                        },
                        navigationIcon = { BackButton(onBack) },
                        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
                        windowInsets = WindowInsets(0, 0, 0, 0),
                    )
                }
                if (!barShown) Box(Modifier.padding(start = 4.dp, top = 4.dp)) { BackButton(onBack) }
            }
        }
    }
}

@Composable
private fun BackButton(onBack: () -> Unit) {
    IconButton(onClick = onBack) {
        Icon(SimpIcons.ArrowBackIosNew, contentDescription = "Indietro", tint = MaterialTheme.colorScheme.onSurface, modifier = Modifier.size(24.dp))
    }
}

/**
 * The header of an object page as the reference design draws a playlist: the artwork's colour fading into the
 * page, the centred artwork (round for an artist), the title, the subtitle (the artist link), the facts,
 * the round actions with the toggles on the left and shuffle on the right, and the note.
 */
@Composable
private fun PageHeader(header: Header, back: Boolean, onAction: (PageAction) -> Unit) {
    val url = when (val art = header.art) {
        is Art.Cover -> art.url
        is Art.Round -> art.url
        else -> null
    }
    val theme = rememberArtworkTheme(url)
    val amoled = LocalUiStyle.current == StyleChoice.AMOLED
    val glow = theme?.takeIf { !amoled }?.let { argbColor(it.player) } ?: if (artworkTintsApp()) MaterialTheme.colorScheme.surfaceContainerHighest else MaterialTheme.colorScheme.primaryContainer
    val page = MaterialTheme.colorScheme.background
    val flatGlow = if (amoled) page else glow
    Column(
        Modifier
            .fillMaxWidth()
            .background(Brush.verticalGradient(0f to flatGlow.copy(alpha = 0.85f), 0.75f to page, 1f to page))
            .windowInsetsPadding(WindowInsets.statusBars)
            .padding(top = if (back) 48.dp else 16.dp),
    ) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            val round = header.art is Art.Round
            ArtThumb(header.art, Modifier.size(if (round) 220.dp else 250.dp))
        }
        Column(Modifier.padding(horizontal = 20.dp)) {
            Spacer(Modifier.height(20.dp))
            Text(
                header.title,
                style = MaterialTheme.typography.titleLarge,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 2,
                modifier = Modifier.semantics { heading() },
            )
            header.subtitle?.let { subtitle ->
                Spacer(Modifier.height(4.dp))
                Text(
                    subtitle,
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    modifier = if (header.subtitleOpens) Modifier.clickable { onAction(PageAction.OPEN_ARTIST) } else Modifier,
                )
            }
            val facts = listOf(header.meta, header.kicker).filter { it.isNotBlank() }.joinToString(" • ")
            if (facts.isNotEmpty()) {
                Spacer(Modifier.height(4.dp))
                Text(facts.replace(" · ", " • "), style = MaterialTheme.typography.bodyMedium, maxLines = 2)
            }
            if (header.buttons.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                HeaderActions(header.buttons, onAction)
            }
            header.note?.let { note ->
                Spacer(Modifier.height(4.dp))
                Text(note, style = MaterialTheme.typography.bodyMedium, maxLines = 4)
            }
            Spacer(Modifier.height(12.dp))
        }
    }
}

/** What a header button looks like as one of the reference design's round actions; null: a labelled button. */
private fun HeaderButton.icon(): ImageVector? = when (action) {
    PageAction.PLAY -> SimpIcons.PlayCircle
    PageAction.SHUFFLE -> SimpIcons.Shuffle
    PageAction.SAVE -> if (on) SimpIcons.Favorite else SimpIcons.FavoriteBorder
    PageAction.RADIO -> SimpIcons.Sensors
    PageAction.DOWNLOAD_ALL -> SimpIcons.DownloadForOffline
    PageAction.NEW_PLAYLIST -> SimpIcons.Add
    PageAction.RENAME -> SimpIcons.Edit
    PageAction.DELETE -> SimpIcons.Delete
    PageAction.SIGN_OUT -> SimpIcons.Logout
    PageAction.VERIFY -> SimpIcons.CheckCircle
    PageAction.RETRY -> SimpIcons.Refresh
    PageAction.FOLLOW, PageAction.RELATION, PageAction.OPEN_ARTIST -> null
}

@Composable
private fun HeaderActions(buttons: List<HeaderButton>, onAction: (PageAction) -> Unit) {
    val left = buttons.filter { it.action != PageAction.SHUFFLE && it.action != PageAction.RADIO }
    val right = buttons.filter { it.action == PageAction.SHUFFLE || it.action == PageAction.RADIO }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            left.forEach { button -> HeaderAction(button, onAction) }
        }
        right.forEach { button -> HeaderAction(button, onAction) }
    }
}

@Composable
private fun HeaderAction(button: HeaderButton, onAction: (PageAction) -> Unit) {
    val icon = button.icon()
    if (icon == null) {
        OutlinedButton(onClick = { onAction(button.action) }, enabled = button.enabled) {
            Text(button.label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface, textAlign = TextAlign.Center)
        }
        return
    }
    val tint = when {
        button.action == PageAction.SAVE && button.on -> dev.psytify.app.design.PsytifyM3Colors.FAVORITE
        button.on -> MaterialTheme.colorScheme.primary
        else -> MaterialTheme.colorScheme.onSurface
    }
    IconButton(onClick = { onAction(button.action) }, enabled = button.enabled, modifier = Modifier.size(48.dp)) {
        Icon(
            icon,
            contentDescription = button.label,
            tint = if (button.enabled) tint else tint.copy(alpha = 0.38f),
            modifier = Modifier.size(if (button.primary) 40.dp else 28.dp),
        )
    }
}
