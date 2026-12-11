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
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Covers
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.ThemeMode
import dev.psytify.app.rust.Art
import dev.psytify.app.rust.CoverPreview
import dev.psytify.app.rust.HeaderButton
import dev.psytify.app.rust.PageAction
import dev.psytify.app.rust.Route
import dev.psytify.app.rust.Row as PageRow
import dev.psytify.app.ui.OpenPage
import dev.psytify.app.ui.PageScreen
import dev.psytify.app.ui.m3.CoverPreviewContent
import dev.psytify.app.ui.m3.LibraryScreen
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
 * A playlist's own image (D-026) drawn with made-up state: the playlist page with an image of its own and its
 * two extra buttons, the same page while the image is on its way, and the preview sheet's content. The picture
 * is a drawn one ([FakeArt]), not a file from a phone: the photo picker and the upload are not exercised here.
 * `./gradlew :app:recordRoborazziDebug --tests '*CoverShotTest'` writes them to `app/build/outputs/roborazzi/`.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-420dpi")
class CoverShotTest {
    private val own = FakeArt.SPRING

    /** The playlist page as the core builds it for a playlist with its own image. */
    private val withImage = FakeData.playlist.let { page ->
        val header = page.header!!
        page.copy(
            header = header.copy(
                art = Art.Cover(own),
                buttons = header.buttons.filter { it.action != PageAction.SAVE } + listOf(
                    HeaderButton(PageAction.CHANGE_IMAGE, "Cambia immagine", false, false, true),
                    HeaderButton(PageAction.REMOVE_IMAGE, "Rimuovi immagine", false, false, true),
                    HeaderButton(PageAction.RENAME, "Rinomina", false, false, true),
                    HeaderButton(PageAction.DELETE, "Elimina", false, false, true),
                ),
                note = null,
            ),
        )
    }

    /** The same while the server has the bytes: the buttons that change it are off and a line says why. */
    private val uploading = withImage.copy(
        header = withImage.header!!.copy(
            buttons = withImage.header!!.buttons.map {
                if (it.action == PageAction.CHANGE_IMAGE || it.action == PageAction.REMOVE_IMAGE) it.copy(enabled = false) else it
            },
            note = "Carico l'immagine…",
        ),
    )

    /** A playlist without one: the generated art and only «Cambia immagine». */
    private val without = FakeData.playlist.let { page ->
        val header = page.header!!
        page.copy(
            header = header.copy(
                buttons = header.buttons.filter { it.action != PageAction.SAVE } +
                    HeaderButton(PageAction.CHANGE_IMAGE, "Cambia immagine", false, false, true),
                note = null,
            ),
        )
    }

    /** The library with the first playlist drawn from its own image. */
    private val library = FakeData.library.copy(
        rows = FakeData.library.rows.map { row ->
            if (row is PageRow.Item && row.key == "p1") row.copy(art = Art.Cover(own)) else row
        },
    )

    private var page = withImage
    private val core = FakeCore(pages = { route -> if (route is Route.Library) library else page })

    @Before
    fun setUp() {
        System.setProperty("jna.library.path", File("../../target/debug").absolutePath)
        core.install()
        CoreHub.settingsChanged(FakeData.settings)
        runBlocking {
            listOf(FakeArt.SEIGAIHA, FakeArt.TRAIN, FakeArt.CANAL, FakeArt.MIZU, FakeArt.LANTERNS, FakeArt.FOG, FakeArt.PORTRAIT, FakeArt.SPRING).forEach { url ->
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
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/$name.png")
    }

    @Test
    fun playlistWithItsOwnImage() {
        page = withImage
        shot("cover_playlist") { PageScreen(OpenPage(core, Route.Playlist("sera")), onTap = {}, onBack = {}) }
    }

    @Test
    fun playlistWhileTheImageIsOnItsWay() {
        page = uploading
        shot("cover_playlist_uploading") { PageScreen(OpenPage(core, Route.Playlist("sera")), onTap = {}, onBack = {}) }
    }

    @Test
    fun playlistWithoutAnImage() {
        page = without
        shot("cover_playlist_none") { PageScreen(OpenPage(core, Route.Playlist("sera")), onTap = {}, onBack = {}) }
    }

    @Test
    fun library() = shot("cover_library") {
        LibraryScreen(OpenPage(core, Route.Library), onTap = {}, onMenu = {}, onImport = {}, onScrolling = {})
    }

    /** The sheet's content (Material's sheet is a second window the test cannot capture). */
    @Test
    fun previewSheet() = shot("cover_preview") {
        val preview = CoverPreview(error = null, facts = "PNG · 1,3 MB", preview = FakeArt.cover(own, 256))
        Box(Modifier.align(Alignment.BottomCenter).background(MaterialTheme.colorScheme.surfaceContainerHigh)) {
            CoverPreviewContent(preview, onConfirm = {}, onCancel = {})
        }
    }

    /** A format the app cannot draw: the quiet tile and the note. */
    @Test
    fun previewSheetWithoutAPicture() = shot("cover_preview_none") {
        val preview = CoverPreview(error = null, facts = "AVIF · 640,0 kB", preview = null)
        Box(Modifier.align(Alignment.BottomCenter).background(MaterialTheme.colorScheme.surfaceContainerHigh)) {
            CoverPreviewContent(preview, onConfirm = {}, onCancel = {})
        }
    }
}
