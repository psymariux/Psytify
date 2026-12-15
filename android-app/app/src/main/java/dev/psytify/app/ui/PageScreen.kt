// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/other/PlaylistScreen.kt and AlbumScreen.kt
// (the header: the artwork's colour fading into the page, the centred artwork, title, subtitle, the year
// and kind line, the row of round actions; the top bar that shows the title once the header scrolls away).
// Changes: one screen for every object page the Rust core builds (album, artist, playlist, external
// source, profile, downloads); the buttons come from the core's `Header`; the header is Psytify's Moonlit hero
// (D-017): a left-aligned cover with its own soft light, display title, mono lines, pill and round actions.
package dev.psytify.app.ui

import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyM3Colors
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.m3.Artwork
import dev.psytify.app.ui.m3.MixArt
import dev.psytify.app.ui.m3.MonoMeta
import dev.psytify.app.ui.m3.MoonShapes
import dev.psytify.app.ui.m3.PhoneGutter
import dev.psytify.app.ui.m3.PillButton
import dev.psytify.app.ui.m3.RoundIconButton
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.BorderStroke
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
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
import dev.psytify.app.ui.icon.AddPhotoAlternate
import dev.psytify.app.ui.icon.HideImage
import dev.psytify.app.ui.icon.ArrowBackIosNew
import dev.psytify.app.ui.icon.CheckCircle
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.Delete
import dev.psytify.app.ui.icon.DownloadForOffline
import dev.psytify.app.ui.icon.Edit
import dev.psytify.app.ui.icon.Favorite
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.Globe
import dev.psytify.app.ui.icon.Lock
import dev.psytify.app.ui.icon.Logout
import dev.psytify.app.ui.icon.PlayCircle
import dev.psytify.app.ui.icon.PlaylistAdd
import dev.psytify.app.ui.icon.Refresh
import dev.psytify.app.ui.icon.Sensors
import dev.psytify.app.ui.icon.Share2
import dev.psytify.app.ui.icon.Shuffle
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.UserPlus
import dev.psytify.app.ui.m3.ArtThumb
import dev.psytify.app.ui.m3.BottomBarClearance
import dev.psytify.app.ui.m3.M3PageList
import dev.psytify.app.ui.m3.titleMarquee
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** An open page of the core: its latest view as a flow. Closing it closes the page in the bridge. */
class OpenPage(val core: PsytifyCore, val route: Route) : PageListener {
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
    // «Cambia immagine» is the app's: the photo picker is an activity result, so the core is not asked.
    val pickImage = rememberPlaylistImageFlow(page.core)
    val act = { action: PageAction ->
        val route = page.route
        if (action == PageAction.CHANGE_IMAGE && route is Route.Playlist) {
            pickImage(route.id)
        } else {
            onTap(page.handle.act(shown?.version ?: 0UL, action))
        }
    }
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
                    item(key = "header") {
                        PageHeader(header, back = onBack != null, onAction = act, mix = page.route is Route.Mix)
                    }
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
                                style = PsytifyText.SECTION_TITLE,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                modifier = Modifier.titleMarquee(),
                            )
                        },
                        navigationIcon = { Box(Modifier.padding(start = PsytifyLayout.S1)) { BackButton(onBack) } },
                        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
                        windowInsets = WindowInsets(0, 0, 0, 0),
                    )
                }
                if (!barShown) Box(Modifier.padding(start = PsytifyLayout.S3, top = PsytifyLayout.S2)) { BackButton(onBack) }
            }
        }
    }
}

@Composable
private fun BackButton(onBack: () -> Unit) {
    RoundIconButton(
        SimpIcons.ArrowBackIosNew,
        "Indietro",
        onBack,
        size = PsytifyLayout.CONTROL_LARGE,
        container = MaterialTheme.colorScheme.background.copy(alpha = 0.6f),
        iconSize = PsytifyLayout.ICON,
    )
}

/**
 * The hero header of an object page (D-017): the cover at `HERO` (round for an artist), flat (D-019), the mono
 * kicker, the title in display type, the subtitle (the artist link), the mono facts, then
 * the pill «Riproduci» and the round actions, and the note. Left-aligned on the page's gutter, as the Home hero.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PageHeader(header: Header, back: Boolean, onAction: (PageAction) -> Unit, mix: Boolean = false) {
    val colors = MaterialTheme.colorScheme
    val round = header.art is Art.Round
    Column(
        Modifier
            .fillMaxWidth()
            .windowInsetsPadding(WindowInsets.statusBars)
            .padding(top = if (back) PsytifyLayout.S8 else PsytifyLayout.S5, bottom = PsytifyLayout.S5)
            .padding(horizontal = PhoneGutter),
    ) {
        val side = if (round) 220.dp else 264.dp
        // Flat (D-019): no light or shadow around the art.
        Box(Modifier.size(side)) {
            when (val art = header.art) {
                // A personal mix (D-037): its lead picture under the Psytify mark, or the typographic card with its
                // name; with a picture the name is the title just below, so the art does not repeat it.
                is Art.Cover -> if (mix) {
                    MixArt(header.kicker, header.title, art.url, side, shape = MoonShapes.Hero, band = false)
                } else {
                    Artwork(art.url, Modifier.fillMaxSize(), shape = MoonShapes.Hero, large = true)
                }
                is Art.Round -> Artwork(art.url, Modifier.fillMaxSize(), shape = CircleShape, large = true)
                else -> ArtThumb(art, Modifier.fillMaxSize().clip(MoonShapes.Hero))
            }
        }
        Spacer(Modifier.height(PsytifyLayout.S5))
        val isPublic = header.publicToggle
        if (isPublic != null) {
            Surface(
                modifier = Modifier
                    .clip(CircleShape)
                    .clickable(onClickLabel = "Cambia visibilità della playlist") {
                        onAction(PageAction.TOGGLE_PUBLIC)
                    },
                shape = CircleShape,
                color = colors.surfaceContainerHigh,
                border = BorderStroke(1.dp, colors.outlineVariant),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = PsytifyLayout.S2, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = if (isPublic) SimpIcons.Globe else SimpIcons.Lock,
                        contentDescription = null,
                        modifier = Modifier.size(14.dp),
                        tint = colors.primary,
                    )
                    MonoMeta(header.kicker, color = colors.primary)
                }
            }
            Spacer(Modifier.height(PsytifyLayout.S2))
        } else if (header.kicker.isNotBlank()) {
            if (header.showOwnerStrip) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = SimpIcons.Globe,
                        contentDescription = null,
                        modifier = Modifier.size(14.dp),
                        tint = colors.primary,
                    )
                    MonoMeta(header.kicker, color = colors.primary)
                }
            } else {
                MonoMeta(header.kicker, color = colors.primary)
            }
            Spacer(Modifier.height(PsytifyLayout.S2))
        }
        Text(
            header.title,
            style = if (header.title.length > 28) PsytifyText.PAGE_TITLE else PsytifyText.DISPLAY,
            color = colors.onSurface,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading() },
        )
        if (header.showOwnerStrip) {
            Spacer(Modifier.height(PsytifyLayout.S3))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
                verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                if (header.canInvite) {
                    Surface(
                        modifier = Modifier
                            .size(26.dp)
                            .clip(CircleShape)
                            .clickable(onClickLabel = "Invita collaboratori") {
                                onAction(PageAction.INVITE_COLLABORATORS)
                            },
                        shape = CircleShape,
                        color = colors.surfaceContainerHigh,
                        border = BorderStroke(1.dp, colors.outlineVariant),
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                imageVector = SimpIcons.Add,
                                contentDescription = "Invita collaboratori",
                                modifier = Modifier.size(14.dp),
                                tint = colors.onSurface,
                            )
                        }
                    }
                }
                val ownerName = header.subtitle ?: "Tu"
                val ownerAvatar = header.ownerAvatar
                if (ownerAvatar != null) {
                    Artwork(ownerAvatar, Modifier.size(24.dp), shape = CircleShape)
                } else {
                    val initial = ownerName.firstOrNull { it.isLetterOrDigit() }?.uppercaseChar()?.toString() ?: "P"
                    Box(
                        modifier = Modifier
                            .size(24.dp)
                            .clip(CircleShape)
                            .background(colors.surfaceContainerHighest),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            initial,
                            style = PsytifyText.METADATA.copy(fontWeight = FontWeight.Bold),
                            color = colors.onSurface,
                        )
                    }
                }
                Text(
                    ownerName,
                    style = PsytifyText.SECONDARY_BODY.copy(fontWeight = FontWeight.SemiBold),
                    color = colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = if (header.subtitleOpens) {
                        Modifier.clip(MoonShapes.Soft).clickable(onClickLabel = "Apri il profilo") {
                            onAction(PageAction.OPEN_ARTIST)
                        }
                    } else {
                        Modifier
                    },
                )
                if (header.meta.isNotBlank()) {
                    Text(
                        "• ${header.meta}",
                        style = PsytifyText.SECONDARY_BODY,
                        color = colors.onSurfaceVariant,
                        maxLines = 2,
                    )
                }
            }
        } else {
            header.subtitle?.let { subtitle ->
                Spacer(Modifier.height(PsytifyLayout.S2))
                Text(
                    subtitle,
                    style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Medium),
                    color = colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = if (header.subtitleOpens) {
                        Modifier.clip(MoonShapes.Soft).clickable(onClickLabel = "Apri l'artista") { onAction(PageAction.OPEN_ARTIST) }
                    } else {
                        Modifier
                    },
                )
            }
            if (header.meta.isNotBlank()) {
                Spacer(Modifier.height(PsytifyLayout.S1))
                MonoMeta(header.meta, maxLines = 2)
            }
        }
        if (header.buttons.isNotEmpty()) {
            Spacer(Modifier.height(PsytifyLayout.S5))
            HeaderActions(header.buttons, onAction)
        }
        header.note?.let { note ->
            Spacer(Modifier.height(PsytifyLayout.S4))
            Text(note, style = PsytifyText.SECONDARY_BODY, color = colors.onSurfaceVariant, maxLines = 4)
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
    PageAction.SAVE_PLAYLIST -> SimpIcons.PlaylistAdd
    PageAction.NEW_PLAYLIST -> SimpIcons.Add
    PageAction.RENAME -> SimpIcons.Edit
    PageAction.SHARE -> SimpIcons.Share2
    PageAction.INVITE_COLLABORATORS -> SimpIcons.UserPlus
    PageAction.CHANGE_IMAGE -> SimpIcons.AddPhotoAlternate
    PageAction.REMOVE_IMAGE -> SimpIcons.HideImage
    PageAction.DELETE -> SimpIcons.Delete
    PageAction.SIGN_OUT -> SimpIcons.Logout
    PageAction.VERIFY -> SimpIcons.CheckCircle
    PageAction.RETRY -> SimpIcons.Refresh
    PageAction.FOLLOW,
    PageAction.RELATION,
    PageAction.OPEN_ARTIST,
    PageAction.CLEAR_HISTORY,
    PageAction.TOGGLE_PUBLIC,
    PageAction.CANCEL_BATCH,
    PageAction.REMOVE_TRACKS,
    PageAction.CANCEL_ALL,
    PageAction.REMOVE_ALL,
    -> null
}

private fun HeaderButton.pillIcon(): ImageVector? = when (action) {
    PageAction.CANCEL_BATCH, PageAction.CANCEL_ALL -> SimpIcons.Close
    PageAction.REMOVE_TRACKS, PageAction.REMOVE_ALL -> SimpIcons.Delete
    else -> null
}

/** The primary action as the pill, the others as round buttons after it; a labelled one as a soft pill. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HeaderActions(buttons: List<HeaderButton>, onAction: (PageAction) -> Unit) {
    val primary = buttons.firstOrNull { it.primary && it.icon() != null }
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        primary?.let { button ->
            PillButton(
                button.label,
                onClick = { onAction(button.action) },
                icon = SimpIcons.PlayArrow.takeIf { button.action == PageAction.PLAY } ?: button.icon(),
                enabled = button.enabled,
            )
        }
        buttons.filter { it != primary }.forEach { button -> HeaderAction(button, onAction) }
    }
}

@Composable
private fun HeaderAction(button: HeaderButton, onAction: (PageAction) -> Unit) {
    val icon = button.icon()
    if (icon == null) {
        PillButton(button.label, onClick = { onAction(button.action) }, icon = button.pillIcon(), filled = false, enabled = button.enabled)
        return
    }
    val colors = MaterialTheme.colorScheme
    RoundIconButton(
        icon,
        button.label,
        onClick = { onAction(button.action) },
        tint = colors.onSurface,
        container = if (button.on && button.action != PageAction.SAVE) colors.surfaceContainerHighest else colors.surfaceContainerHigh,
        state = if (button.on) "attivo" else null,
        enabled = button.enabled,
    )
}
