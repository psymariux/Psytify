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
import androidx.compose.ui.layout.onSizeChanged
import dev.psytify.app.rust.DjAction
import dev.psytify.app.ui.m3.DjStageDialog
import dev.psytify.app.ui.m3.ListeningLauncher
import dev.psytify.app.ui.m3.LocalBottomOverlay
import dev.psytify.app.ui.m3.LocalListening
import dev.psytify.app.ui.m3.WrappedStoryDialog
import dev.psytify.app.ui.m3.BottomBarFade
import androidx.compose.ui.platform.LocalDensity
import dev.psytify.app.design.PsytifyM3Motion
import dev.psytify.app.ui.m3.BarTab
import dev.psytify.app.ui.m3.PsytifyBottomBar
import dev.psytify.app.ui.m3.LibraryScreen
import dev.psytify.app.ui.m3.ConnectSheet
import dev.psytify.app.ui.m3.MiniPlayer
import dev.psytify.app.ui.m3.NowPlayingSheet
import dev.psytify.app.ui.m3.RemotePlayingBar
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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.TextButton
import dev.psytify.app.core.Updates
import dev.psytify.app.rust.UpdateControl
import dev.psytify.app.rust.UpdateLine
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import dev.psytify.app.design.LocalReduceMotion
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

/** The full-screen listening surfaces that can be open over the shell (the DJ's stage and the Wrapped story). */
private const val STAGE_DJ = "dj"
private const val STAGE_WRAPPED = "wrapped"

/** A place of the navigation: the tab, how deep its stack is and the key on top (none at the tab's first screen). */
private fun placeKey(tab: Tab, depth: Int, top: String?): String = "${tab.name}/$depth/${top.orEmpty()}"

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
    val motion = settings?.motion ?: MotionChoice.FULL
    val still = remember(motion, system) { reduceMotion(motion, system.animationsOff, system.powerSaver) }
    // The core's first publication ends the opening animation's wait (it plays once per process, over the shell).
    val ready = settings != null || CoreHub.core == null
    CompositionLocalProvider(LocalReduceMotion provides still) { IntroHost(ready) { Shell() } }
}

/** The shell without the opening animation: internal for the navigation tests, which drive it with a fake core. */
@Composable
internal fun Shell() {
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
        val connect by CoreHub.connect.collectAsStateWithLifecycle()
        val dj by CoreHub.dj.collectAsStateWithLifecycle()
        val wrapped by CoreHub.wrapped.collectAsStateWithLifecycle()
        var tab by rememberSaveable { mutableStateOf(Tab.HOME) }
        // The DJ's stage or the Wrapped story, open over the shell (null: neither).
        var stage by rememberSaveable { mutableStateOf<String?>(null) }
        val listening = remember(core) {
            ListeningLauncher(
                openDj = { stage = STAGE_DJ },
                startDj = {
                    core.dj(DjAction.Start)
                    stage = STAGE_DJ
                },
                openWrapped = { stage = STAGE_WRAPPED },
            )
        }
        var playerOpen by rememberSaveable { mutableStateOf(false) }
        var showConnect by rememberSaveable { mutableStateOf(false) }
        val settings by CoreHub.settings.collectAsStateWithLifecycle()
        // «Video» in place of the lyrics (D-027), a UI preference in config.json: shown until the core says it.
        var clipChosen by remember { mutableStateOf<Boolean?>(null) }
        val clipOn = clipChosen ?: settings?.clip ?: true
        LaunchedEffect(settings?.clip) { clipChosen = null }
        val stacks = rememberSaveable(saver = StacksSaver) { mutableStateMapOf() }
        var query by rememberSaveable { mutableStateOf("") }
        val failure by CoreHub.failure.collectAsStateWithLifecycle()
        val offeredUpdate by CoreHub.offeredUpdate.collectAsStateWithLifecycle()
        // A YouTube link shared to the app (ACTION_SEND): it plays as soon as the core is there.
        val shared by CoreHub.sharedLink.collectAsStateWithLifecycle()
        LaunchedEffect(shared) {
            val link = shared ?: return@LaunchedEffect
            CoreHub.takeSharedLink()
            core.playVideoLink(link)?.let { CoreHub.notice(it, true) } ?: CoreHub.notice("Apro il video…", false)
        }
        // A Psytify deep link (ACTION_VIEW: psytify://... or https://sharemusic.psymariux.dev/...).
        val deepLink by CoreHub.deepLink.collectAsStateWithLifecycle()
        LaunchedEffect(deepLink) {
            val uri = deepLink ?: return@LaunchedEffect
            CoreHub.takeDeepLink()
            if (!core.openDeepLink(uri)) {
                CoreHub.notice("Link Psytify non riconosciuto", true)
            }
        }
        val saved = rememberSaveableStateHolder()
        val stack = stacks[tab].orEmpty()
        // Every change of a back stack goes through here: a screen that leaves the stack leaves its saved state too
        // (the open settings category, a scroll), so opening it again starts at its top, as on Android's own nav.
        fun setStack(of: Tab, keys: List<String>) {
            val before = stacks[of].orEmpty()
            before.forEachIndexed { ix, key ->
                if (keys.getOrNull(ix) != key) saved.removeState(placeKey(of, ix + 1, key))
            }
            stacks[of] = keys
        }
        fun open(route: Route) {
            playerOpen = false
            setStack(tab, (stacks[tab].orEmpty() + routeKey(route)).takeLast(MAX_STACK))
        }
        fun select(chosen: Tab) {
            // The tab that is already open goes back to its first screen.
            if (chosen == tab) {
                setStack(tab, emptyList())
                return
            }
            // «Impostazioni» stays with the moment it was opened: the tab that is left closes it, so coming back to
            // that tab shows the tab's own screen (on Profilo, the sign-in form), never the settings left open.
            val left = stacks[tab].orEmpty()
            if (SETTINGS_KEY in left) setStack(tab, left.filter { it != SETTINGS_KEY })
            tab = chosen
        }
        // «Impostazioni» opens on the tab in use, over what is shown: back returns there.
        fun openSettings() {
            val keys = stacks[tab].orEmpty()
            if (keys.lastOrNull() != SETTINGS_KEY) setStack(tab, (keys + SETTINGS_KEY).takeLast(MAX_STACK))
        }
        // «Profilo» and «Accedi a Psytify» of the Home's menu: the Profilo tab at its first screen, the
        // profile or the sign-in form, whatever was open on it before.
        fun openProfile() {
            if (tab != Tab.PROFILE) select(Tab.PROFILE)
            setStack(Tab.PROFILE, emptyList())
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
                    Tab.entries.forEach { each -> stacks[each]?.let { keys -> setStack(each, keys.filter { it != gone }) } }
                }
                is Tap.Nothing -> {}
            }
        }
        fun showMenu(view: MenuView) {
            menu = view
        }
        LaunchedEffect(Unit) { CoreHub.opens.collect { route -> open(route) } }
        // An invite link was looked up: «Unirti a …?». Only its «Accetta» joins the playlist.
        LaunchedEffect(Unit) { CoreHub.dialogs.collect { asked -> dialog = asked } }
        // Each time the app comes back: the Home loads if it has not (the core may have restarted).
        LifecycleStartEffect(core) {
            core.home(HomeAction.ENSURE)
            onStopOrDispose {}
        }
        val effectivePlayback = remember(playback, connect) { CoreHub.effectivePlayback(playback, connect) }
        val current = effectivePlayback?.takeIf { it.snapshot.track != null }
        val showPlayer = playerOpen && current != null

        BackHandler(enabled = !showPlayer && stack.isNotEmpty()) { setStack(tab, stack.dropLast(1)) }
        BackHandler(enabled = !showPlayer && stack.isEmpty() && tab != Tab.HOME) { select(Tab.HOME) }
        // With Home at its root no handler is on: Android plays its own back-to-home animation.

        val covered = menu != null || dialog != null || importing != null || showPlayer || showConnect || stage != null
        // What a sheet or the player covers is out of TalkBack's reach: focus stays on top.
        val hidden = Modifier.clearAndSetSemantics {}
        val still = LocalReduceMotion.current

        // What covers the bottom of the screens, as last measured: the bar with the mini player (less its fade, which
        // the page dissolves into) and the card of a core that did not restart. A screen keeps its last control above
        // it (a form's button would otherwise sit under the mini player). A notice passes over the page, as a snackbar.
        var barPx by remember { mutableIntStateOf(0) }
        var problemPx by remember { mutableIntStateOf(0) }
        val overlay = with(LocalDensity.current) {
            val problem = if (failure != null) problemPx.toDp() else 0.dp
            if (barPx == 0) 0.dp else if (problem > 0.dp) problem + barPx.toDp() else barPx.toDp() - BottomBarFade
        }

        Box(Modifier.fillMaxSize().then(if (covered) hidden else Modifier)) {
            val top = stack.lastOrNull()
            val place = placeKey(tab, stack.size, top)
            CompositionLocalProvider(LocalBottomOverlay provides overlay, LocalListening provides listening) {
                AnimatedContent(
                    targetState = place,
                    modifier = Modifier.fillMaxSize(),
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
                        val back = { setStack(shownTab, stacks[shownTab].orEmpty().dropLast(1)) }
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
                                onProfile = ::openProfile,
                                onSettings = ::openSettings,
                                onScrolling = {},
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
                                // A Psytify link pasted in the search opens inside the app, never the browser.
                                onOpenLink = { link ->
                                    query = ""
                                    core.searchInput("")
                                    if (!core.openDeepLink(link)) CoreHub.notice("Link Psytify non riconosciuto", true)
                                },
                                onClose = { select(Tab.HOME) },
                                modifier = screen,
                            )
                            shownTab == Tab.LIBRARY -> LibraryScreen(
                                rememberPage(core, Route.Library),
                                ::onTap,
                                ::showMenu,
                                onImport = { importing = "" },
                                onScrolling = {},
                                modifier = screen,
                            )
                            shownTab == Tab.PROFILE -> ProfileTab(
                                core,
                                ::onTap,
                                ::showMenu,
                                onOpen = ::open,
                                onSettings = ::openSettings,
                                modifier = screen,
                            )
                            else -> EmptyState("Questa schermata arriva presto.")
                        }
                    }
                }
            }
            Column(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth(),
            ) {
                if (top != SETTINGS_KEY) {
                    UpdatePromptBanner(
                        update = settings?.update,
                        offeredTag = offeredUpdate,
                        onDownload = {
                            CoreHub.dismissOfferedUpdate()
                            core.settings(SettingsAction.DownloadUpdate)
                        },
                        onInstall = { core.updatePackage()?.let { path -> Updates.install(context, path) } },
                        onDismiss = {
                            CoreHub.dismissOfferedUpdate()
                            core.settings(SettingsAction.DismissUpdate)
                        },
                    )
                }
                Notices()
                connect?.target?.let { remote ->
                    RemotePlayingBar(remote.deviceName, onClick = { showConnect = true })
                }
                failure?.let { reason -> CoreProblem(reason, onRetry = { core.retryStart() }, modifier = Modifier.onSizeChanged { problemPx = it.height }) }
                PsytifyBottomBar(
                    modifier = Modifier.onSizeChanged { barPx = it.height },
                    selected = when (tab) {
                        Tab.SEARCH -> BarTab.SEARCH
                        Tab.LIBRARY -> BarTab.LIBRARY
                        Tab.PROFILE -> BarTab.PROFILE
                        else -> BarTab.HOME
                    },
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
                                    // The jam lives in the Profilo tab, as its way in. Not `select` once there: on the
                                    // open tab it would empty the stack, the jam just put on it included.
                                    if (tab != Tab.PROFILE) select(Tab.PROFILE)
                                    val jam = routeKey(Route.Jam)
                                    val profile = stacks[Tab.PROFILE].orEmpty()
                                    if (profile.lastOrNull() != jam) setStack(Tab.PROFILE, (profile + jam).takeLast(MAX_STACK))
                                },
                                modifier = modifier,
                                remoteDevice = connect?.target?.deviceName,
                                onConnect = { showConnect = true },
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
                remoteDevice = connect?.target?.deviceName,
                onConnect = { showConnect = true },
            )
        }
        if (showConnect) {
            ConnectSheet(
                connect = connect,
                core = core,
                onDismiss = { showConnect = false },
            )
        }
        when (stage) {
            STAGE_DJ -> DjStageDialog(dj, core, onClose = { stage = null })
            STAGE_WRAPPED -> WrappedStoryDialog(wrapped, core, onClose = { stage = null })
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

/** In-app update banner shown above the bottom bar when an update is offered, downloading, or ready. */
@Composable
private fun UpdatePromptBanner(
    update: UpdateLine?,
    offeredTag: String?,
    onDownload: () -> Unit,
    onInstall: () -> Unit,
    onDismiss: () -> Unit,
) {
    val active = update?.takeUnless { it.control is UpdateControl.Check }
    val text = active?.text ?: offeredTag?.let { "Nuova versione $it disponibile." } ?: return
    val control = active?.control ?: UpdateControl.Download
    val closable = active?.closable ?: true

    ElevatedCard(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        shape = RoundedCornerShape(12.dp),
        colors = CardDefaults.elevatedCardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    ) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
            Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface)
            Spacer(Modifier.height(8.dp))
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                when (control) {
                    UpdateControl.Download -> FilledTonalButton(onClick = onDownload) {
                        Text("Aggiorna", style = MaterialTheme.typography.bodyMedium)
                    }
                    is UpdateControl.Steps -> {
                        val percent = control.percent?.toInt()
                        if (percent == null) {
                            CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                        } else {
                            LinearProgressIndicator(
                                progress = { percent / 100f },
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                    UpdateControl.Install -> FilledTonalButton(onClick = onInstall) {
                        Text("Installa", style = MaterialTheme.typography.bodyMedium)
                    }
                    is UpdateControl.Check -> {}
                }
                if (closable) {
                    Spacer(Modifier.weight(1f))
                    TextButton(onClick = onDismiss) {
                        Text("Non ora", style = MaterialTheme.typography.labelSmall)
                    }
                }
            }
        }
    }
}
