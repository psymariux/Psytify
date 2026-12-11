package dev.psytify.app.shots

import androidx.compose.material3.ColorScheme
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.rust.ArtworkTheme
import dev.psytify.app.rust.Cover
import dev.psytify.app.rust.LyricsCursor
import dev.psytify.app.rust.M3Scheme
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.NoHandle
import dev.psytify.app.rust.PageAction
import dev.psytify.app.rust.PageHandle
import dev.psytify.app.rust.PageListener
import dev.psytify.app.rust.PageView
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.QueueEntry
import dev.psytify.app.rust.QueuePage
import dev.psytify.app.rust.Route
import dev.psytify.app.rust.RowAction
import dev.psytify.app.rust.RowPage
import dev.psytify.app.rust.SettingsAction
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.TrackItem

/** A page that only shows [view]: every tap does nothing. */
class FakePage(private val view: PageView) : PageHandle(NoHandle) {
    override fun act(version: ULong, action: PageAction): Tap = Tap.Nothing
    override fun chip(version: ULong, row: UInt, chip: UInt) {}
    override fun enqueue(version: ULong, row: UInt): Boolean = false
    override fun menu(version: ULong, row: UInt): MenuView? = null
    override fun rowAction(version: ULong, row: UInt, action: RowAction): Tap = Tap.Nothing
    override fun rows(offset: UInt, limit: UInt): RowPage =
        RowPage(view.version, offset, view.rows.drop(offset.toInt()).take(limit.toInt()))
    override fun tap(version: ULong, row: UInt): Tap = Tap.Nothing
    override fun close() {}
}

/**
 * The core as the screens see it, without the native library: drawn covers and palettes, a fixed queue and
 * fixed pages. Only what the rendered screens ask for is answered.
 */
open class FakeCore(
    private val queue: List<TrackItem> = FakeData.queue,
    private val pages: (Route) -> PageView = { FakeData.album },
) : PsytifyCore(NoHandle) {
    override suspend fun artwork(url: String): Cover? = FakeArt.cover(url, 192)
    override suspend fun artworkSide(url: String, side: UInt): Cover? = FakeArt.cover(url, 384)
    override suspend fun artworkTheme(url: String): ArtworkTheme? {
        val palette = FakeArt.palette(url) ?: return null
        val scheme = PsytifyIdentity.SCHEME.toM3()
        return ArtworkTheme(
            seed = palette.vibrant ?: 0u,
            dark = scheme,
            light = scheme,
            vibrant = scheme,
            palette = palette,
            player = palette.darkVibrant ?: 0u,
            immersive = palette.darkMuted ?: 0u,
            glowDark = palette.lightVibrant,
            glowLight = palette.vibrant,
            backdrop = FakeArt.cover(url, 16)!!,
        )
    }
    override fun queuePage(offset: UInt, limit: UInt): QueuePage = QueuePage(
        version = 1u,
        total = queue.size.toUInt(),
        current = 0u,
        offset = offset,
        entries = queue.withIndex().drop(offset.toInt()).take(limit.toInt()).map { QueueEntry(it.index.toUInt(), it.value) },
        summary = "${queue.size} brani",
    )
    override fun queueMenu(version: ULong, position: UInt): MenuView? = null
    override fun lyricsCursor(version: ULong, positionMs: ULong): LyricsCursor = LyricsCursor(2u, 0u, null)
    override fun lyricsSeek(version: ULong, line: UInt) {}
    override fun showLyrics(on: Boolean) {}
    override fun showVideo(on: Boolean) {}
    override fun playback(action: PlaybackAction) {}
    override fun toggleLike() {}
    override fun settings(action: SettingsAction) {}
    override fun openPage(route: Route, listener: PageListener): PageHandle {
        val view = pages(route)
        listener.pageChanged(view)
        return FakePage(view)
    }
    override fun close() {}

    /** Makes this the core the screens and the cover cache ask ([CoreHub.core] has a private setter). */
    fun install() {
        CoreHub::class.java.getDeclaredField("core").apply { isAccessible = true }.set(CoreHub, this)
    }
}

private fun androidx.compose.ui.graphics.Color.argb(): UInt = (value shr 32).toUInt()

/** The identity scheme in the core's form, for the drawn covers' themes. */
fun ColorScheme.toM3(): M3Scheme = M3Scheme(
    primary.argb(), onPrimary.argb(), primaryContainer.argb(), onPrimaryContainer.argb(), inversePrimary.argb(),
    secondary.argb(), onSecondary.argb(), secondaryContainer.argb(), onSecondaryContainer.argb(),
    tertiary.argb(), onTertiary.argb(), tertiaryContainer.argb(), onTertiaryContainer.argb(),
    background.argb(), onBackground.argb(), surface.argb(), onSurface.argb(), surfaceVariant.argb(), onSurfaceVariant.argb(),
    surfaceTint.argb(), inverseSurface.argb(), inverseOnSurface.argb(), error.argb(), onError.argb(), errorContainer.argb(),
    onErrorContainer.argb(), outline.argb(), outlineVariant.argb(), scrim.argb(), surfaceBright.argb(), surfaceDim.argb(),
    surfaceContainer.argb(), surfaceContainerHigh.argb(), surfaceContainerHighest.argb(), surfaceContainerLow.argb(),
    surfaceContainerLowest.argb(), primaryFixed.argb(), primaryFixedDim.argb(), onPrimaryFixed.argb(), onPrimaryFixedVariant.argb(),
    secondaryFixed.argb(), secondaryFixedDim.argb(), onSecondaryFixed.argb(), onSecondaryFixedVariant.argb(),
    tertiaryFixed.argb(), tertiaryFixedDim.argb(), onTertiaryFixed.argb(), onTertiaryFixedVariant.argb(),
)
