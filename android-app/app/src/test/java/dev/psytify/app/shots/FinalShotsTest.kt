package dev.psytify.app.shots

import android.app.Application
import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.onRoot
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Covers
import dev.psytify.app.core.Playback
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.ThemeMode
import dev.psytify.app.rust.AccountSnapshot
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.LyricsCursor
import dev.psytify.app.rust.SignInStep
import dev.psytify.app.ui.SignInScreen
import dev.psytify.app.ui.m3.BarTab
import dev.psytify.app.ui.m3.FullscreenLyricsContent
import dev.psytify.app.ui.m3.HomeScreen
import dev.psytify.app.ui.m3.MiniPlayer
import dev.psytify.app.ui.m3.PsytifyBottomBar
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.junit.runners.model.Statement
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import dev.psytify.app.rust.SocialMarks

/**
 * The screens of the phone fixes (the foot of the full-screen lyrics at several widths and at a large font, the
 * plain navigation bar, the sign-in form empty, filled and with an error), drawn with made-up state:
 * `./gradlew :app:recordRoborazziDebug` writes them to `app/build/outputs/roborazzi/final_*.png`.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-420dpi")
class FinalShotsTest {
    private val core = FakeCore()

    @Before
    fun setUp() {
        System.setProperty("jna.library.path", File("../../target/debug").absolutePath)
        core.install()
        CoreHub.lyricsChanged(FakeData.lyrics)
        CoreHub.settingsChanged(FakeData.settings)
        runBlocking {
            listOf(FakeArt.SEIGAIHA, FakeArt.TRAIN, FakeArt.CANAL, FakeArt.SPRING, FakeArt.MIZU, FakeArt.LANTERNS, FakeArt.FOG, FakeArt.PORTRAIT)
                .forEach { url ->
                    Covers.get(url)
                    Covers.getLarge(url)
                }
        }
    }

    private val compose = createComposeRule()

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
        repeat(20) { compose.mainClock.advanceTimeBy(100) }
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/final_$name.png")
    }

    private val playback get() = Playback(FakeData.playback, receivedAt = 0L)

    private fun lyrics(name: String) = shot(name) {
        ForceDarkContent {
            FullscreenLyricsContent(playback, core, FakeData.lyrics, LyricsCursor(3u, 0u, null), onQueue = {}, onDismiss = {})
        }
    }

    @Test
    @Config(qualifiers = "w360dp-h780dp-420dpi")
    fun lyrics360() = lyrics("lyrics_360")

    @Test
    @Config(qualifiers = "w393dp-h852dp-420dpi")
    fun lyrics393() = lyrics("lyrics_393")

    @Test
    fun lyrics412() = lyrics("lyrics_412")

    @Test
    @Config(qualifiers = "w480dp-h900dp-420dpi")
    fun lyrics480() = lyrics("lyrics_480")

    @Test
    @Config(qualifiers = "w360dp-h780dp-420dpi")
    fun lyrics360Large() {
        RuntimeEnvironment.setFontScale(1.3f)
        lyrics("lyrics_360_x1.3")
    }

    @Test
    @Config(qualifiers = "w412dp-h915dp-420dpi")
    fun lyrics412Large() {
        RuntimeEnvironment.setFontScale(1.3f)
        lyrics("lyrics_412_x1.3")
    }

    @Test
    @Config(qualifiers = "w915dp-h412dp-land-420dpi")
    fun lyricsLandscape() = lyrics("lyrics_land")

    @Test
    @Config(qualifiers = "w360dp-h780dp-420dpi")
    fun home360WithBar() = shot("home_360") {
        HomeScreen(FakeData.home, playingTitle = null, onTile = { _, _, _ -> }, onRetry = {}, onProfile = {}, onSettings = {}, onScrolling = {})
        PsytifyBottomBar(
            selected = BarTab.HOME,
            onSelect = {},
            modifier = Modifier.align(Alignment.BottomCenter),
            miniPlayer = { slot ->
                MiniPlayer(playback, SocialMarks(false, false, 0u, 0u, 0u), send = {}, onLike = {}, onOpen = {}, onJam = {}, modifier = slot)
            },
        )
    }

    @Test
    fun barSearchSelected() = shot("bar_search") {
        PsytifyBottomBar(selected = BarTab.SEARCH, onSelect = {}, modifier = Modifier.align(Alignment.BottomCenter))
    }

    private fun account(error: String? = null, busy: Boolean = false) = AccountSnapshot(
        state = AccountState.SIGNED_OUT,
        step = SignInStep.Form,
        busy = busy,
        error = error,
        handle = null,
        name = null,
        avatarUrl = null,
        needsProfile = false,
        saving = false,
    )

    @Test
    fun signInEmpty() = shot("signin_empty") { SignInScreen(core, account()) }

    @Test
    fun signInError() = shot("signin_error") {
        SignInScreen(core, account(error = "Password errata. Riprova."))
    }

    /** The form with both fields typed: the button is on (the accent's fill) and the hint is gone. */
    @Test
    fun signInFilled() {
        compose.setContent {
            PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) { SignInScreen(core, account()) }
            }
        }
        val fields = compose.onAllNodes(hasSetTextAction())
        fields[0].performTextInput("ada@example.org")
        fields[1].performTextInput("una-password-lunga")
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/final_signin_filled.png")
    }
}
