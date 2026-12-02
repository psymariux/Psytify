package dev.psytify.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.ui.unit.dp
import dev.psytify.app.rust.PlayerState
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import dev.psytify.app.design.PsytifyM3Motion
import dev.psytify.app.ui.m3.BarTab
import dev.psytify.app.ui.m3.FoldingBottomBar
import dev.psytify.app.ui.m3.LibraryScreen
import dev.psytify.app.ui.m3.MiniPlayer
import dev.psytify.app.ui.m3.NowPlayingSheet
import dev.psytify.app.ui.m3.CoreProblem
import dev.psytify.app.ui.m3.EmptyState
import dev.psytify.app.ui.m3.ImportPlaylistDialog
import dev.psytify.app.ui.m3.Notices
import dev.psytify.app.ui.m3.PlaylistDialog
import dev.psytify.app.ui.m3.TrackSheet
import dev.psytify.app.ui.m3.HomeScreen as M3HomeScreen
import dev.psytify.app.ui.m3.SearchScreen as M3SearchScreen
import androidx.compose.ui.semantics.clearAndSetSemantics
import dev.psytify.app.rust.SettingsAction
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.LocalUiStyle
import dev.psytify.app.rust.StyleChoice
import dev.psytify.app.ui.m3.LocalGlassSource
import dev.psytify.app.ui.m3.glassSource
import dev.psytify.app.ui.m3.rememberGlassSource
import dev.psytify.app.rust.MotionChoice
import dev.psytify.app.rust.reduceMotion
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.ui.Alignment
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.HomeAction
import dev.psytify.app.rust.Route
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.DialogView
import dev.psytify.app.rust.MenuView
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import dev.psytify.app.rust.routeKey
import dev.psytify.app.rust.routeOfKey

/** Pages kept in one tab's back stack, at most (as the desktop's history). */
private const val MAX_STACK = 50

/** The settings screen in a back stack: not a page of the core, so not a `routeKey`. */
private const val SETTINGS_KEY = "settings-screen"

/** Separates the tab from the route key when the stacks are saved. */
private const val STACK_SEP = '\u001e'

/** Each tab's back stack of route keys (`routeKey`), saved across a process death. */
private val StacksSaver = listSaver<SnapshotStateMap<Tab, List<String>>, String>(
    save = { stacks -> stacks.flatMap { (tab, keys) -> keys.map { "${tab.name}$STACK_SEP$it" } } },
    restore = { saved ->
        val stacks = mutableStateMapOf<Tab, List<String>>()
        saved.forEach { entry ->
            val parts = entry.split(STACK_SEP, limit = 2)
            val tab = Tab.entries.find { it.name == parts.first() }
            if (tab != null && parts.size == 2) stacks[tab] = stacks[tab].orEmpty() + parts[1]
        }
        stacks
    },
)

/**
 * The phone shell: the chosen tab's screen (its first screen, or the top of its back stack), the
 * mini player above the tab bar and, over all of it, the full-screen player. Back closes the queue,
 * then the player, then the open page, then goes back to Home. What is open survives a rotation and
 * a process death (saveable state); what plays and what the pages show come back from the core.
 */
@Composable
fun PsytifyApp() {
    val settings by CoreHub.settings.collectAsStateWithLifecycle()
    val system = rememberSystemMotion()
    val motion = settings?.motion ?: MotionChoice.SYSTEM
    val still = remember(motion, system) { reduceMotion(motion, system.animationsOff, system.powerSaver) }
    val glass = LocalUiStyle.current == StyleChoice.LIQUID_GLASS
    val source = rememberGlassSource(MaterialTheme.colorScheme.background)
    CompositionLocalProvider(
        LocalReduceMotion provides still,
        LocalGlassSource provides source.takeIf { glass },
    ) { Shell() }
}

@Composable
private fun Shell() {
    val core = CoreHub.core
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        if (core == null) {
            Text(
                CoreHub.startError ?: "Il core non è partito.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(WindowInsets.statusBars.asPaddingValues()).padding(16.dp),
                maxLines = 4,
            )
            return@Box
        }
        val home by CoreHub.home.collectAsStateWithLifecycle()
        val marks by CoreHub.marks.collectAsStateWithLifecycle()
        val playback by CoreHub.playback.collectAsStateWithLifecycle()
        var tab by rememberSaveable { mutableStateOf(Tab.HOME) }
        var playerOpen by rememberSaveable { mutableStateOf(false) }
        val settings by CoreHub.settings.collectAsStateWithLifecycle()
        // «Video» on the media slot, a UI preference in config.json: shown until the core says it.
        var clipChosen by remember { mutableStateOf<Boolean?>(null) }
        val clipOn = clipChosen ?: settings?.clip ?: false
        LaunchedEffect(settings?.clip) { clipChosen = null }
        val stacks = rememberSaveable(saver = StacksSaver) { mutableStateMapOf() }
        var query by rememberSaveable { mutableStateOf("") }
        val failure by CoreHub.failure.collectAsStateWithLifecycle()
        // A YouTube link shared to the app (ACTION_SEND): it plays as soon as the core is there.
        val shared by CoreHub.sharedLink.collectAsStateWithLifecycle()
        LaunchedEffect(shared) {
            val link = shared ?: return@LaunchedEffect
            CoreHub.takeSharedLink()
            core.playVideoLink(link)?.let { CoreHub.notice(it, true) } ?: CoreHub.notice("Apro il video…", false)
        }
        val saved = rememberSaveableStateHolder()
        val stack = stacks[tab].orEmpty()
        // The folding bar: open at the top of Home and Library and while scrolling up, folded in Search.
        var barExpanded by rememberSaveable { mutableStateOf(true) }
        fun open(route: Route) {
            playerOpen = false
            stacks[tab] = (stacks[tab].orEmpty() + routeKey(route)).takeLast(MAX_STACK)
        }
        fun select(chosen: Tab) {
            // The tab that is already open goes back to its first screen.
            if (chosen == tab) stacks[tab] = emptyList() else tab = chosen
            barExpanded = chosen != Tab.SEARCH
        }
        var menu by remember { mutableStateOf<MenuView?>(null) }
        var dialog by remember { mutableStateOf<DialogView?>(null) }
        // «Importa playlist»: the pasted link while its dialog is open (null: closed).
        var importing by rememberSaveable { mutableStateOf<String?>(null) }
        val context = LocalContext.current
        fun onTap(tap: Tap) {
            when (tap) {
                is Tap.Open -> open(tap.route)
                is Tap.Search -> query = tap.query
                is Tap.Copy -> copyText(context, tap.text)
                is Tap.Share -> shareText(context, tap.text)
                is Tap.Dialog -> dialog = tap.dialog
                is Tap.Leave -> {
                    val gone = routeKey(tap.route)
                    Tab.entries.forEach { each -> stacks[each]?.let { keys -> stacks[each] = keys.filter { it != gone } } }
                }
                is Tap.Nothing -> {}
            }
        }
        fun showMenu(view: MenuView) {
            menu = view
        }
        LaunchedEffect(Unit) { CoreHub.opens.collect { route -> open(route) } }
        // Each time the app comes back: the Home loads if it has not (the core may have restarted).
        LifecycleStartEffect(core) {
            core.home(HomeAction.ENSURE)
            onStopOrDispose {}
        }
        val current = playback?.takeIf { it.snapshot.track != null }
        val showPlayer = playerOpen && current != null

        BackHandler(enabled = !showPlayer && stack.isNotEmpty()) { stacks[tab] = stack.dropLast(1) }
        BackHandler(enabled = !showPlayer && stack.isEmpty() && tab != Tab.HOME) { select(Tab.HOME) }
        // With Home at its root no handler is on: Android plays its own back-to-home animation.

        val covered = menu != null || dialog != null || importing != null || showPlayer
        // What a sheet or the player covers is out of TalkBack's reach: focus stays on top.
        val hidden = Modifier.clearAndSetSemantics {}
        val still = LocalReduceMotion.current

        Box(Modifier.fillMaxSize().then(if (covered) hidden else Modifier)) {
            val top = stack.lastOrNull()
            val place = "${tab.name}/${stack.size}/${top.orEmpty()}"
            val glassSource = LocalGlassSource.current
            AnimatedContent(
                targetState = place,
                modifier = Modifier.fillMaxSize().then(if (glassSource != null) Modifier.glassSource(glassSource) else Modifier),
                transitionSpec = {
                    if (still) {
                        fadeIn(tween(PsytifyM3Motion.SHORT_MS)) togetherWith fadeOut(tween(PsytifyM3Motion.SHORT_MS))
                    } else {
                        (fadeIn(tween(PsytifyM3Motion.NAV_MS)) + slideInHorizontally(tween(PsytifyM3Motion.NAV_MS)) { -it / 4 })
                            .togetherWith(fadeOut(tween(PsytifyM3Motion.NAV_MS)) + slideOutHorizontally(tween(PsytifyM3Motion.NAV_MS)) { it / 4 })
                    }
                },
                label = "navigation",
            ) { shownPlace ->
                val parts = shownPlace.split('/', limit = 3)
                val shownTab = Tab.entries.find { it.name == parts[0] } ?: Tab.HOME
                val shownTop = parts.getOrNull(2)?.takeIf { it.isNotEmpty() }
                val route = shownTop?.let(::routeOfKey)
                val screen = Modifier.fillMaxSize()
                // Each place keeps its scroll while another is on top of it.
                saved.SaveableStateProvider(shownPlace) {
                    val back = { stacks[shownTab] = stacks[shownTab].orEmpty().dropLast(1) }
                    when {
                        shownTop == SETTINGS_KEY -> SettingsScreen(core, onBack = back, modifier = screen)
                        route is Route.Friends -> FriendsScreen(core, rememberPage(core, route), ::onTap, back, ::showMenu, screen)
                        route is Route.Jam -> JamScreen(core, rememberPage(core, route), ::onTap, back, ::showMenu, screen)
                        route != null -> PageScreen(rememberPage(core, route), ::onTap, screen, onBack = back, onMenu = ::showMenu)
                        shownTab == Tab.HOME -> M3HomeScreen(
                            home = home,
                            playingTitle = current?.snapshot?.takeIf { it.state is PlayerState.Playing }?.track?.title,
                            onTile = { version, shelf, tile -> onTap(core.activateHome(version, shelf.toUInt(), tile.toUInt())) },
                            onRetry = { core.home(HomeAction.RETRY) },
                            onProfile = { select(Tab.PROFILE) },
                            onSettings = {
                                tab = Tab.PROFILE
                                stacks[Tab.PROFILE] = (stacks[Tab.PROFILE].orEmpty() + SETTINGS_KEY).takeLast(MAX_STACK)
                            },
                            onScrolling = { onTop -> if (tab == Tab.HOME) barExpanded = onTop },
                            modifier = screen,
                        )
                        shownTab == Tab.SEARCH -> M3SearchScreen(
                            rememberPage(core, Route.Search),
                            query,
                            onQuery = { text ->
                                query = text
                                core.searchInput(text)
                            },
                            onTap = ::onTap,
                            onMenu = ::showMenu,
                            onImport = { link -> importing = link },
                            onPlayVideo = { link -> core.playVideoLink(link)?.let { CoreHub.notice(it, true) } ?: CoreHub.notice("Apro il video…", false) },
                            onClose = { select(Tab.HOME) },
                            modifier = screen,
                        )
                        shownTab == Tab.LIBRARY -> LibraryScreen(
                            rememberPage(core, Route.Library),
                            ::onTap,
                            ::showMenu,
                            onImport = { importing = "" },
                            onScrolling = { onTop -> if (tab == Tab.LIBRARY) barExpanded = onTop },
                            modifier = screen,
                        )
                        shownTab == Tab.PROFILE -> ProfileTab(
                            core,
                            ::onTap,
                            ::showMenu,
                            onOpen = ::open,
                            onSettings = { stacks[Tab.PROFILE] = (stacks[Tab.PROFILE].orEmpty() + SETTINGS_KEY).takeLast(MAX_STACK) },
                            modifier = screen,
                        )
                        else -> EmptyState("Questa schermata arriva presto.")
                    }
                }
            }
            Column(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth(),
            ) {
                Notices()
                failure?.let { reason -> CoreProblem(reason, onRetry = { core.retryStart() }) }
                FoldingBottomBar(
                    selected = when (tab) {
                        Tab.SEARCH -> BarTab.SEARCH
                        Tab.LIBRARY -> BarTab.LIBRARY
                        Tab.PROFILE -> BarTab.PROFILE
                        else -> BarTab.HOME
                    },
                    expanded = barExpanded,
                    onExpand = { barExpanded = true },
                    onSelect = { chosen ->
                        select(
                            when (chosen) {
                                BarTab.HOME -> Tab.HOME
                                BarTab.LIBRARY -> Tab.LIBRARY
                                BarTab.PROFILE -> Tab.PROFILE
                                BarTab.SEARCH -> Tab.SEARCH
                            },
                        )
                    },
                    miniPlayer = current?.let { now ->
                        { modifier ->
                            MiniPlayer(
                                now,
                                marks,
                                send = core::playback,
                                onLike = { core.toggleLike() },
                                onOpen = { playerOpen = true },
                                onJam = {
                                    // The jam lives in the Profilo tab, as its way in.
                                    val jam = routeKey(Route.Jam)
                                    val profile = stacks[Tab.PROFILE].orEmpty()
                                    if (profile.lastOrNull() != jam) stacks[Tab.PROFILE] = (profile + jam).takeLast(MAX_STACK)
                                    select(Tab.PROFILE)
                                },
                                modifier = modifier,
                            )
                        }
                    },
                )
            }
        }
        if (showPlayer) {
            NowPlayingSheet(
                playback = current,
                core = core,
                clipOn = clipOn,
                onClipOn = { on ->
                    clipChosen = on
                    core.settings(SettingsAction.Clip(on))
                },
                onDismiss = { playerOpen = false },
                onMenu = ::showMenu,
            )
        }
        menu?.let { open ->
            TrackSheet(
                open,
                onChoose = { choice ->
                    menu = null
                    onTap(core.choose(open.id, choice))
                },
                onDismiss = {
                    menu = null
                    core.closeMenu(open.id)
                },
            )
        }
        importing?.let { link ->
            ImportPlaylistDialog(
                link,
                onImport = { url -> core.importPlaylist(url) },
                onClose = { importing = null },
            )
        }
        dialog?.let { open ->
            PlaylistDialog(
                open,
                onConfirm = { text ->
                    dialog = null
                    onTap(core.confirmDialog(open.id, text))
                },
                onCancel = {
                    dialog = null
                    core.cancelDialog(open.id)
                },
            )
        }
    }
}

/** «Copia titolo e artista»: Android 13 and later confirm a copy themselves; before, a notice does. */
private fun copyText(context: Context, text: String) {
    val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return
    clipboard.setPrimaryClip(ClipData.newPlainText("Psytify", text))
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) CoreHub.notice("Copiato negli appunti", false)
}

/** «Condividi»: the system's share sheet with the title and the artist. */
private fun shareText(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null))
}
