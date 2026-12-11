package dev.psytify.app.shots

import android.app.Application
import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Covers
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.ThemeMode
import dev.psytify.app.ui.IntroHost
import dev.psytify.app.ui.IntroState
import dev.psytify.app.ui.m3.BarTab
import dev.psytify.app.ui.m3.PsytifyBottomBar
import dev.psytify.app.ui.m3.HomeScreen
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.junit.runners.model.Statement
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The phone's opening animation (D-025) over the Home, drawn at fixed times of the test clock into
 * `app/build/outputs/roborazzi/intro/` (a frame sequence for a contact sheet). The clock is driven by hand: it is a
 * look at the sequence, not a measure of how smooth a device draws it.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-420dpi")
class IntroShots {
    private val core = FakeCore(pages = { FakeData.album })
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

    @Before
    fun setUp() {
        System.setProperty("jna.library.path", File("../../target/debug").absolutePath)
        core.install()
        CoreHub.settingsChanged(FakeData.settings)
        runBlocking {
            listOf(FakeArt.SEIGAIHA, FakeArt.TRAIN, FakeArt.CANAL, FakeArt.SPRING, FakeArt.MIZU, FakeArt.LANTERNS, FakeArt.FOG, FakeArt.PORTRAIT)
                .forEach { url ->
                    Covers.get(url)
                    Covers.getLarge(url)
                }
        }
        IntroState.started = false
    }

    private fun sequence(prefix: String, reduced: Boolean, times: List<Int>) {
        compose.mainClock.autoAdvance = false
        compose.setContent {
            PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
                CompositionLocalProvider(LocalReduceMotion provides reduced) {
                    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
                        IntroHost(ready = true) {
                            Box(Modifier.fillMaxSize()) {
                                HomeScreen(FakeData.home, playingTitle = null, onTile = { _, _, _ -> }, onRetry = {}, onProfile = {}, onSettings = {}, onScrolling = {})
                                PsytifyBottomBar(
                                    selected = BarTab.HOME,
                                    onSelect = {},
                                    modifier = Modifier.align(Alignment.BottomCenter),
                                    miniPlayer = null,
                                )
                            }
                        }
                    }
                }
            }
        }
        var now = 0
        for (t in times) {
            compose.mainClock.advanceTimeBy((t - now).toLong())
            now = t
            compose.onRoot().captureRoboImage("build/outputs/roborazzi/intro/${prefix}_${"%04d".format(t)}.png")
        }
    }

    @Test
    fun sequence() = sequence("phone", reduced = false, times = listOf(16, 120, 240, 360, 480, 560, 620, 700, 780, 860, 940, 1100))

    @Test
    fun reducedMotion() = sequence("phone_reduced", reduced = true, times = listOf(16, 100, 180, 240, 300, 500))
}
