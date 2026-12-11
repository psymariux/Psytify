package dev.psytify.app.ui

import android.app.Application
import android.content.ComponentName
import android.view.ViewGroup
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.ThemeMode
import dev.psytify.app.rust.AccountSnapshot
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.ClipStatus
import dev.psytify.app.rust.HomeAction
import dev.psytify.app.rust.SignInProvider
import dev.psytify.app.rust.SignInStep
import dev.psytify.app.rust.VideoSnapshot
import dev.psytify.app.shots.FakeCore
import dev.psytify.app.shots.FakeData
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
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

/** The core as the sign-in sees it: it remembers what the form sent, and answers the shell's few calls. */
private class SignInCore : FakeCore() {
    val signIns = mutableListOf<String>()
    val providers = mutableListOf<SignInProvider>()
    override fun home(action: HomeAction) {}
    override fun signIn(identifier: String, password: String) {
        signIns += identifier
    }
    override fun signInWith(provider: SignInProvider) {
        providers += provider
    }
    override fun signUp(email: String, username: String, password: String) {}
    override fun submitCode(code: String) {}
    override fun resendCode() {}
    override fun cancelSignIn() {}
    override fun dismissSignInError() {}
    override fun signOut() {}
    override fun saveProfile(handle: String, displayName: String) {}
    override fun searchInput(text: String) {}
    override fun retryStart() {}
    override fun setVisible(visible: Boolean) {}
}

private fun account(
    state: AccountState = AccountState.SIGNED_OUT,
    step: SignInStep = SignInStep.Form,
    busy: Boolean = false,
    error: String? = null,
    handle: String? = null,
) = AccountSnapshot(
    state = state,
    step = step,
    busy = busy,
    error = error,
    handle = handle,
    name = handle,
    avatarUrl = null,
    needsProfile = state == AccountState.SIGNED_IN && handle == null,
    saving = false,
)

/**
 * The way to the sign-in form on a phone, through the real shell ([Shell]) with a fake core: the form is what
 * «Accedi a Psytify» and the Profilo tab show (never the settings left open, the «Suono» page with the equaliser),
 * and its button can be scrolled above the mini player and the bar and pressed, on a small phone and with large text.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w360dp-h640dp-xhdpi")
class SignInReachTest {
    private val core = SignInCore()

    private val compose = createAndroidComposeRule<ComponentActivity>()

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

    @Before
    fun setUp() {
        System.setProperty("jna.library.path", File("../../target/debug").absolutePath)
        core.install()
        CoreHub.settingsChanged(FakeData.settings)
        CoreHub.homeChanged(FakeData.home)
        CoreHub.lyricsChanged(FakeData.lyrics)
        CoreHub.videoChanged(VideoSnapshot(hasClip = false, status = ClipStatus.Idle, failures = 0u))
        CoreHub.accountChanged(account())
    }

    /** The shell with the mini player up (something is playing), transitions as short fades. */
    private fun shell() {
        CoreHub.playbackChanged(FakeData.playback)
        compose.setContent { Themed { Shell() } }
        settle()
    }

    @Composable
    private fun Themed(content: @Composable () -> Unit) {
        PsytifyM3Theme(mode = ThemeMode.DARK, accent = PsytifyIdentity.SCHEME) {
            CompositionLocalProvider(LocalReduceMotion provides true) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) { content() }
            }
        }
    }

    /** Long enough for a transition (a short fade with reduced motion) and the covers. */
    private fun settle() {
        repeat(15) { compose.mainClock.advanceTimeBy(100) }
        compose.waitForIdle()
    }

    private fun role(role: Role) = SemanticsMatcher.expectValue(SemanticsProperties.Role, role)

    /** A place of the bottom bar. */
    private fun bar(label: String): SemanticsNodeInteraction = compose.onNode(hasText(label) and role(Role.Tab) and hasClickAction())

    /** A finger's tap: a real touch at the node's centre, so whatever lies on top there (the mini player, the bar) takes it. */
    private fun tap(node: SemanticsNodeInteraction) {
        node.performClick()
        settle()
    }

    private fun tapText(text: String) = tap(compose.onNode(hasText(text) and hasClickAction()))

    private fun gear() = compose.onNode(hasContentDescription("Impostazioni") and hasClickAction())

    private val formLine = "Accedi per ascoltare con i tuoi amici"

    private fun assertSignInForm() {
        compose.onNode(hasText(formLine)).assertIsDisplayed()
        assertEquals("the settings are still on screen", 0, compose.onAllNodes(hasText("Suono")).fetchSemanticsNodes().size)
    }

    /** The Home's account menu, then one of its entries. */
    private fun homeMenu(entry: String) {
        tap(compose.onNode(hasContentDescription("Account, Ospite") and hasClickAction()))
        tapText(entry)
    }

    @Test
    fun accediFromTheHomeMenuShowsTheFormAfterTheSettingsWereOpened() {
        shell()
        homeMenu("Impostazioni")
        tapText("Suono")
        compose.onNode(hasText("Suono")).assertIsDisplayed()
        tap(bar("Home"))
        homeMenu("Accedi a Psytify")
        assertSignInForm()
    }

    @Test
    fun theProfiloTabShowsTheFormAfterTheSettingsWereOpenedFromHome() {
        shell()
        homeMenu("Impostazioni")
        tapText("Suono")
        tap(bar("Home"))
        tap(bar("Profilo"))
        assertSignInForm()
    }

    @Test
    fun backFromTheSettingsOpenedOnHomeReturnsToHome() {
        shell()
        homeMenu("Impostazioni")
        compose.onNode(hasText("Aspetto")).assertIsDisplayed()
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        settle()
        compose.onNode(hasContentDescription("Account, Ospite")).assertIsDisplayed()
        assertTrue("Home is the chosen place", bar("Home").fetchSemanticsNode().config.getOrElse(SemanticsProperties.Selected) { false })
    }

    @Test
    fun theProfiloTabAgainGoesBackToTheFormAndTheSettingsOpenAtTheirList() {
        shell()
        tap(bar("Profilo"))
        assertSignInForm()
        tap(gear())
        tapText("Suono")
        compose.onNode(hasText("Suono")).assertIsDisplayed()
        // The tab that is open, chosen again: its first screen.
        tap(bar("Profilo"))
        assertSignInForm()
        // The settings open again at their list, not at «Suono» where they were left.
        tap(gear())
        compose.onNode(hasText("Aspetto")).assertIsDisplayed()
        compose.onNode(hasText("Impostazioni")).assertIsDisplayed()
    }

    @Test
    fun leavingTheProfiloTabClosesItsSettings() {
        shell()
        tap(bar("Profilo"))
        tap(gear())
        tap(bar("Home"))
        tap(bar("Profilo"))
        assertSignInForm()
    }

    /**
     * The text is laid out whole wherever it shows: every character on a line that is drawn (none dropped by a line
     * limit or an ellipsis), no line wider than its box, no line below the box. (`hasVisualOverflow` alone also flags
     * a centred text narrower than its box.)
     */
    private fun assertWhole(text: String) {
        val nodes = compose.onAllNodes(hasText(text, substring = true), useUnmergedTree = true).fetchSemanticsNodes()
        assertTrue("«$text» is not on screen", nodes.isNotEmpty())
        nodes.forEach { node ->
            val layouts = mutableListOf<TextLayoutResult>()
            node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(layouts)
            assertTrue("«$text» has no layout", layouts.isNotEmpty())
            layouts.forEach { layout ->
                val shown = layout.layoutInput.text.text
                val last = layout.lineCount - 1
                assertEquals("«$shown» loses characters", shown.length, layout.getLineEnd(last, visibleEnd = true).let { end -> if (shown.substring(end).isBlank()) shown.length else end })
                assertTrue("«$shown» has an ellipsis", !layout.isLineEllipsized(last))
                assertTrue("«$shown» is cut at the bottom", !layout.didOverflowHeight)
                val box = layout.layoutInput.constraints.maxWidth
                (0..last).forEach { line ->
                    assertTrue("«$shown» is wider than its box", layout.getLineRight(line) - layout.getLineLeft(line) <= box + 0.5f)
                }
            }
        }
    }

    /** Both fields typed, then «Accedi» scrolled into view and pressed: the press must reach the core. */
    private fun signInReachesTheCore() {
        shell()
        tap(bar("Profilo"))
        // The tabs and the providers' names are whole, at this width and at this font size.
        listOf("Crea un account", "GitHub", "Google", "Discord").forEach(::assertWhole)
        val fields = compose.onAllNodes(hasSetTextAction())
        fields[0].performTextInput("ada@example.org")
        fields[1].performTextInput("una-password-lunga")
        settle()
        val accedi = compose.onNode(hasText("Accedi") and role(Role.Button))
        accedi.performScrollTo()
        settle()
        accedi.assertIsEnabled()
        tap(accedi)
        assertEquals("the press went to the mini player or the bar", listOf("ada@example.org"), core.signIns)
        // GitHub, the lowest control, is reachable too.
        compose.onNode(hasText("GitHub", substring = true) and hasClickAction()).performScrollTo()
        settle()
        tap(compose.onNode(hasText("GitHub", substring = true) and hasClickAction()))
        assertEquals(listOf(SignInProvider.GIT_HUB), core.providers)
    }

    @Test
    fun accediCanBePressedOnASmallPhoneWithTheMiniPlayer() = signInReachesTheCore()

    @Test
    @Config(fontScale = 1.3f)
    fun accediCanBePressedOnASmallPhoneWithLargeText() = signInReachesTheCore()

    /** Every account state and sign-in step shows a way on: a control, or what it waits for, and always the gear. */
    @Test
    fun everyAccountStateShowsSomethingToDo() {
        compose.setContent { Themed { ProfileTab(core, {}, {}, {}, {}) } }
        fun check(shown: AccountSnapshot, expect: () -> Unit) {
            compose.runOnUiThread { CoreHub.accountChanged(shown) }
            settle()
            gear().assertIsEnabled()
            expect()
        }
        fun enabled(text: String, role: Role = Role.Button) = compose.onNode(hasText(text) and role(role)).assertIsEnabled()
        check(account(AccountState.UNAVAILABLE)) { compose.onNode(hasText("L'accesso non è configurato in questa versione dell'app.")).assertIsDisplayed() }
        check(account()) {
            compose.onNode(hasText("GitHub", substring = true) and role(Role.Button)).assertIsEnabled()
            compose.onNode(hasText("Crea un account") and role(Role.Tab)).assertIsEnabled()
        }
        check(account(error = "Password errata. Riprova.")) { compose.onNode(hasText("Password errata. Riprova.")).assertExists() }
        // A password sent and on its way: the button says so.
        check(account(AccountState.WORKING, busy = true)) { compose.onNode(hasText("Un momento…")).assertExists() }
        // The saved session being resumed at start: the ring says what it waits for.
        check(account(AccountState.WORKING)) { compose.onNode(hasText("Riprendo l'accesso…")).assertIsDisplayed() }
        check(account(step = SignInStep.Code("a***@example.org"))) {
            enabled("Indietro")
            enabled("Invia di nuovo")
        }
        check(account(AccountState.WORKING, step = SignInStep.Browser(SignInProvider.GOOGLE), busy = true)) { enabled("Annulla") }
        check(account(AccountState.SIGNED_OUT, step = SignInStep.Browser(SignInProvider.DISCORD), error = "Il browser non ha risposto.")) { enabled("Annulla") }
        check(account(AccountState.SIGNED_IN)) {
            enabled("Esci")
            compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().let { assertEquals(2, it.size) }
        }
        check(account(AccountState.SIGNED_IN, handle = "ada")) { compose.onRoot().assertExists() }
    }

    /** Renders for a look: the form at 360 x 640 dp with the mini player, at its top and scrolled to «Accedi». */
    @Test
    fun renderSmallPhoneWithMiniPlayer() {
        shell()
        tap(bar("Profilo"))
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_mini.png")
        compose.onNode(hasText("Accedi") and role(Role.Button)).performScrollTo()
        settle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_mini_accedi.png")
        compose.onNode(hasText("Discord", substring = true) and hasClickAction()).performScrollTo()
        settle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_mini_end.png")
    }

    @Test
    @Config(fontScale = 1.3f)
    fun renderSmallPhoneLargeText() {
        shell()
        tap(bar("Profilo"))
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_font130_top.png")
        compose.onNode(hasText("Crea un account") and role(Role.Tab)).performScrollTo()
        settle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_font130_tabs.png")
        compose.onNode(hasText("Discord", substring = true) and hasClickAction()).performScrollTo()
        settle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_font130_end.png")
        compose.onNode(hasText("Accedi") and role(Role.Button)).performScrollTo()
        settle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_font130_accedi.png")
    }

    /**
     * The keyboard up (an IME inset of 280 dp given to the view, as the system does): the form's viewport ends above it
     * and the password field, focused, stays in view.
     */
    @Test
    fun renderWithKeyboard() {
        shell()
        tap(bar("Profilo"))
        val fields = compose.onAllNodes(hasSetTextAction())
        fields[1].performScrollTo()
        settle()
        tap(fields[1])
        compose.onAllNodes(hasSetTextAction())[1].assertIsFocused()
        compose.runOnUiThread {
            val content = compose.activity.findViewById<ViewGroup>(android.R.id.content)
            val px = (280 * compose.activity.resources.displayMetrics.density).toInt()
            val insets = WindowInsetsCompat.Builder()
                .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, px))
                .setVisible(WindowInsetsCompat.Type.ime(), true)
                .build()
            ViewCompat.dispatchApplyWindowInsets(content.getChildAt(0), insets)
        }
        settle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/signin_360x640_keyboard.png")
        // The focused password field is whole and above the keyboard's top edge (the bounds are clipped by the scroll).
        val root = compose.onRoot().fetchSemanticsNode().boundsInRoot
        val node = fields[1].fetchSemanticsNode()
        val field = node.boundsInRoot
        val keyboardTop = root.bottom - 280 * compose.activity.resources.displayMetrics.density
        assertTrue("password field cut: ${field.height} of ${node.size.height}", field.height >= node.size.height - 1f)
        assertTrue("password field ${field.bottom} under the keyboard top $keyboardTop", field.bottom <= keyboardTop + 1f)
    }
}
