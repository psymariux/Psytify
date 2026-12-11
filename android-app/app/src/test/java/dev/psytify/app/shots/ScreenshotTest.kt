package dev.psytify.app.shots

import android.app.Application
import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.test.core.app.ApplicationProvider
import org.junit.rules.RuleChain
import org.junit.runners.model.Statement
import org.robolectric.Shadows
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import com.github.takahirom.roborazzi.captureRoboImage
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Covers
import dev.psytify.app.core.Playback
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.rust.AccountSnapshot
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.ClipStatus
import dev.psytify.app.rust.LyricsCursor
import dev.psytify.app.rust.VideoSnapshot
import dev.psytify.app.rust.LyricsSnapshot
import dev.psytify.app.rust.LyricsStatus
import dev.psytify.app.rust.SignInStep
import dev.psytify.app.ui.Category
import dev.psytify.app.ui.SignInScreen
import dev.psytify.app.ui.m3.FullscreenLyricsContent
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.ThemeMode
import dev.psytify.app.rust.Route
import dev.psytify.app.rust.SocialMarks
import dev.psytify.app.ui.OpenPage
import dev.psytify.app.ui.PageScreen
import dev.psytify.app.ui.SettingsScreen
import dev.psytify.app.ui.m3.BarTab
import dev.psytify.app.ui.m3.PsytifyBottomBar
import dev.psytify.app.ui.m3.HomeScreen
import dev.psytify.app.ui.m3.LibraryScreen
import dev.psytify.app.ui.m3.MiniPlayer
import dev.psytify.app.ui.m3.NowPlayingStage
import dev.psytify.app.ui.m3.SearchScreen
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyShape
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.ui.QueueList
import dev.psytify.app.ui.m3.PhoneGutter
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The main screens drawn with made-up state on a phone (412 x 915 dp at 2.625, dark), for a look at the
 * Moonlit restyle without a device: `./gradlew :app:recordRoborazziDebug` writes them to
 * `app/build/outputs/roborazzi/`. The core is [FakeCore]; the few pure functions of the bridge (clock text)
 * come from the host build of the library (`cargo build -p psytify-mobile`).
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-420dpi")
class ScreenshotTest {
    private val core = FakeCore(pages = { route ->
        when (route) {
            is Route.Search -> FakeData.search
            is Route.Library -> FakeData.library
            is Route.Playlist -> FakeData.playlist
            is Route.Artist -> FakeData.artist
            else -> FakeData.album
        }
    })

    @Before
    fun setUp() {
        System.setProperty("jna.library.path", File("../../target/debug").absolutePath)
        core.install()
        CoreHub.lyricsChanged(FakeData.lyrics)
        CoreHub.settingsChanged(FakeData.settings)
        // No clip unless a test says so (the hub outlives a test).
        CoreHub.videoChanged(VideoSnapshot(hasClip = false, status = ClipStatus.Idle, failures = 0u))
        // The covers are in the cache before the first frame, as after a first visit.
        runBlocking {
            listOf(FakeArt.SEIGAIHA, FakeArt.TRAIN, FakeArt.CANAL, FakeArt.SPRING, FakeArt.MIZU, FakeArt.LANTERNS, FakeArt.FOG, FakeArt.PORTRAIT)
                .forEach { url ->
                    Covers.get(url)
                    Covers.getLarge(url)
                }
        }
    }

    /** The test clock: driven by hand, so endless animations (marquees, the playing bars) cannot keep it busy. */
    private val compose = createComposeRule()

    /** The compose rule's host activity, known to Robolectric's package manager before the rule starts it. */
    @get:Rule
    val rules: RuleChain = RuleChain.outerRule { base, _ ->
        object : Statement() {
            override fun evaluate() {
                val app = ApplicationProvider.getApplicationContext<Application>()
                Shadows.shadowOf(app.packageManager)
                    .addActivityIfNotPresent(ComponentName(app.packageName, ComponentActivity::class.java.name))
                base.evaluate()
            }
        }
    }.around(compose)

    private fun shot(name: String, content: @Composable BoxScope.() -> Unit) {
        compose.mainClock.autoAdvance = false
        compose.setContent {
            PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) { content() }
            }
        }
        // Long enough for the covers, the palettes and the colour fades to settle.
        repeat(20) { compose.mainClock.advanceTimeBy(100) }
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/$name.png")
    }

    private val playback get() = Playback(FakeData.playback, receivedAt = 0L)

    @Composable
    private fun Bar(tab: BarTab, mini: Boolean, modifier: Modifier) {
        PsytifyBottomBar(
            selected = tab,
            onSelect = {},
            modifier = modifier,
            miniPlayer = if (mini) {
                { slot ->
                    MiniPlayer(playback, SocialMarks(false, false, 0u, 0u, 0u), send = {}, onLike = {}, onOpen = {}, onJam = {}, modifier = slot)
                }
            } else {
                null
            },
        )
    }

    @Composable
    private fun Home() {
        HomeScreen(FakeData.home, playingTitle = null, onTile = { _, _, _ -> }, onRetry = {}, onProfile = {}, onSettings = {}, onScrolling = {})
    }

    @Test
    fun home() = shot("home") {
        Home()
        Bar(BarTab.HOME, mini = false, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun homeLongTitle() = shot("home_long_title") {
        HomeScreen(FakeData.homeLongTitle, playingTitle = null, onTile = { _, _, _ -> }, onRetry = {}, onProfile = {}, onSettings = {}, onScrolling = {})
        Bar(BarTab.HOME, mini = false, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun homeWithMiniPlayer() = shot("home_mini") {
        Home()
        Bar(BarTab.HOME, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun player() = shot("player") {
        ForceDarkContent {
            NowPlayingStage(playback, core, clipOn = false, onClipOn = {}, onDismiss = {}, onMenu = {})
        }
    }

    /** The whole stage on a tall screen: the lyrics card under the transport and «Dopo» under it (D-022). */
    @Test
    @Config(qualifiers = "w412dp-h1240dp-420dpi")
    fun playerTall() = shot("player_tall") {
        ForceDarkContent {
            NowPlayingStage(playback, core, clipOn = false, onClipOn = {}, onDismiss = {}, onMenu = {})
        }
    }

    /** The same stage for a track without lyrics: the card is one quiet line. */
    @Test
    @Config(qualifiers = "w412dp-h1240dp-420dpi")
    fun playerNoLyrics() {
        CoreHub.lyricsChanged(LyricsSnapshot(2u, LyricsStatus.Missing))
        shot("player_no_lyrics") {
            ForceDarkContent {
                NowPlayingStage(playback, core, clipOn = false, onClipOn = {}, onDismiss = {}, onMenu = {})
            }
        }
    }

    @Test
    fun album() = shot("album") {
        PageScreen(OpenPage(core, Route.Album("yoru")), onTap = {}, onBack = {})
        Bar(BarTab.HOME, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun search() = shot("search") {
        SearchScreen(
            OpenPage(core, Route.Search),
            query = "naviglio",
            onQuery = {},
            onTap = {},
            onMenu = {},
            onImport = {},
            onPlayVideo = {},
            onClose = {},
        )
        Bar(BarTab.SEARCH, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun library() = shot("library") {
        LibraryScreen(OpenPage(core, Route.Library), onTap = {}, onMenu = {}, onImport = {}, onScrolling = {})
        Bar(BarTab.LIBRARY, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun settings() = shot("settings") {
        SettingsScreen(core, onBack = {})
        Bar(BarTab.PROFILE, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    /** «Aspetto»: the style (Moonlit or AMOLED) and the colour with their lines. */
    @Test
    fun settingsLook() = shot("settings_look") {
        SettingsScreen(core, onBack = {}, startIn = Category.LOOK)
    }

    @Test
    fun playlist() = shot("playlist") {
        PageScreen(OpenPage(core, Route.Playlist("sera")), onTap = {}, onBack = {})
        Bar(BarTab.LIBRARY, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    @Test
    fun artist() = shot("artist") {
        PageScreen(OpenPage(core, Route.Artist("marea")), onTap = {}, onBack = {})
        Bar(BarTab.SEARCH, mini = true, Modifier.align(Alignment.BottomCenter))
    }

    /** The full-screen lyrics without their dialog window (a dialog is a second root the test cannot capture). */
    @Test
    fun fullscreenLyrics() = shot("lyrics_full") {
        FullscreenLyricsContent(playback, core, FakeData.lyrics, LyricsCursor(3u, 0u, null), onQueue = {}, onDismiss = {})
    }

    /** The same on a phone held sideways: the reference's two columns. */
    @Test
    @Config(qualifiers = "w915dp-h412dp-land-420dpi")
    fun fullscreenLyricsLandscape() = shot("lyrics_full_land") {
        FullscreenLyricsContent(playback, core, FakeData.lyrics, LyricsCursor(3u, 0u, null), onQueue = {}, onDismiss = {})
    }

    /**
     * A track with a suitable clip and the clip chosen (D-027): the clip's slot is the cover's, so the cover stays in
     * it until the first frame (Robolectric decodes no video, so none comes), with the «Copertina» / «Video» chips
     * on it and the switch in the top row; the lyrics card under the transport is the lyrics.
     */
    @Test
    @Config(qualifiers = "w412dp-h1240dp-420dpi")
    fun playerClipOffered() {
        CoreHub.videoChanged(VideoSnapshot(hasClip = true, status = ClipStatus.Loading, failures = 0u))
        shot("player_clip_offered") {
            ForceDarkContent {
                NowPlayingStage(playback, core, clipOn = true, onClipOn = {}, onDismiss = {}, onMenu = {})
            }
        }
    }

    /** The same track with the cover chosen: the cover and the way back to the clip. */
    @Test
    @Config(qualifiers = "w412dp-h1240dp-420dpi")
    fun playerClipDeclined() {
        CoreHub.videoChanged(VideoSnapshot(hasClip = true, status = ClipStatus.Idle, failures = 0u))
        shot("player_clip_declined") {
            ForceDarkContent {
                NowPlayingStage(playback, core, clipOn = false, onClipOn = {}, onDismiss = {}, onMenu = {})
            }
        }
    }

    /** The server's video is a lyric video (`Unsuitable`) or the setting is off (no clip): the cover, no switch. */
    @Test
    @Config(qualifiers = "w412dp-h1240dp-420dpi")
    fun playerClipUnsuitable() {
        CoreHub.videoChanged(VideoSnapshot(hasClip = true, status = ClipStatus.Unsuitable, failures = 0u))
        shot("player_clip_unsuitable") {
            ForceDarkContent {
                NowPlayingStage(playback, core, clipOn = true, onClipOn = {}, onDismiss = {}, onMenu = {})
            }
        }
    }

    /** The full-screen lyrics with a clip on offer: the clip is the background once it frames; the clip button joins the pair at the top right. */
    @Test
    fun fullscreenLyricsClipOffered() {
        CoreHub.videoChanged(VideoSnapshot(hasClip = true, status = ClipStatus.Loading, failures = 0u))
        shot("lyrics_full_clip") {
            FullscreenLyricsContent(playback, core, FakeData.lyrics, LyricsCursor(3u, 0u, null), onQueue = {}, onDismiss = {})
        }
    }

    /** The same held sideways. */
    @Test
    @Config(qualifiers = "w915dp-h412dp-land-420dpi")
    fun fullscreenLyricsClipOfferedLandscape() {
        CoreHub.videoChanged(VideoSnapshot(hasClip = true, status = ClipStatus.Loading, failures = 0u))
        shot("lyrics_full_clip_land") {
            FullscreenLyricsContent(playback, core, FakeData.lyrics, LyricsCursor(3u, 0u, null), onQueue = {}, onDismiss = {})
        }
    }

    @Test
    fun signIn() = shot("sign_in") {
        SignInScreen(
            core,
            AccountSnapshot(
                state = AccountState.SIGNED_OUT,
                step = SignInStep.Form,
                busy = false,
                error = null,
                handle = null,
                name = null,
                avatarUrl = null,
                needsProfile = false,
                saving = false,
            ),
        )
    }

    /** The queue as the player's sheet shows it: the sheet chrome is Material's, the list is ours. */
    @Test
    fun queue() = shot("queue") {
        Column(
            Modifier
                .fillMaxSize()
                .padding(top = 96.dp)
                .clip(RoundedCornerShape(topStart = PsytifyShape.HERO, topEnd = PsytifyShape.HERO))
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .padding(top = PsytifyLayout.S5),
        ) {
            Text(
                "Coda",
                style = PsytifyText.SECTION_TITLE,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S2),
            )
            QueueList(core, queueVersion = 1u, playing = true, onMenu = {}, modifier = Modifier.fillMaxWidth().height(560.dp))
        }
    }
}

