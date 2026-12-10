package dev.psytify.app.ui.m3

import android.app.Application
import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.junit.runners.model.Statement
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config

/** Behaviour of the stage controls: the seek line and the bottom bar. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-420dpi")
class ControlsTest {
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

    /** A tap after the track changed seeks with the new track's callback, not the first one's. */
    @Test
    fun seekUsesTheCurrentCallback() {
        var track by mutableIntStateOf(1)
        var seenBy = 0
        compose.setContent {
            PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
                val current = track
                WaveSeek(
                    fraction = 0.5f,
                    moving = false,
                    color = MaterialTheme.colorScheme.onSurface,
                    label = "Posizione",
                    onScrub = {},
                    onSeek = { seenBy = current },
                    modifier = Modifier.width(300.dp),
                    rest = Color.Gray,
                    thumb = Color.White,
                )
            }
        }
        track = 2
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Posizione").performTouchInput { click(center) }
        compose.waitForIdle()
        assertEquals(2, seenBy)
    }

    /** Every tab shows its name (TalkBack reads it) and only the chosen one is selected. */
    @Test
    fun tabsKeepTheirNamesAndTheChosenOneIsSelected() {
        compose.setContent {
            PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
                PsytifyBottomBar(selected = BarTab.SEARCH, onSelect = {})
            }
        }
        compose.waitForIdle()
        BarTab.entries.forEach { tab ->
            val node = compose.onNodeWithText(tab.label)
            node.assertExists()
            if (tab == BarTab.SEARCH) node.assertIsSelected() else node.assertIsNotSelected()
        }
    }

    /** A tap on a place chooses it. */
    @Test
    fun tappingATabChoosesIt() {
        var chosen: BarTab? = null
        compose.setContent {
            PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
                PsytifyBottomBar(selected = BarTab.HOME, onSelect = { chosen = it })
            }
        }
        compose.onNodeWithText("Libreria").performClick()
        assertEquals(BarTab.LIBRARY, chosen)
    }
}
