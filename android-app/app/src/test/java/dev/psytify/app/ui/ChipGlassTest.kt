package dev.psytify.app.ui

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Regression guard for the «Profilo crashes in Liquid Glass» bug (0.4.1): a glass chip drawn inside the
 * layer the shell records for the glass makes that layer draw itself, a RenderNode cycle that overflows the
 * native stack. Only the chips of a header drawn outside the source (Home, Library) may leave `glass` on;
 * every other `Chip(` call must say `glass = false`.
 */
class ChipGlassTest {
    private val headers = setOf("HomeScreen.kt", "LibraryScreen.kt", "MediaSlot.kt")

    @Test
    fun chipsInsideThePageDoNotSampleTheShellLayer() {
        val root = File("src/main/java/dev/psytify/app/ui")
        assertTrue("ui sources not found from ${File(".").absolutePath}", root.isDirectory)
        // Every call is one line: the arguments and the trailing lambda start on it.
        val call = Regex("""(?<![A-Za-z.])Chip\(""")
        val offenders = root.walkTopDown()
            .filter { it.extension == "kt" && it.name != "Chips.kt" && it.name !in headers }
            .flatMap { file ->
                file.readLines().filter { call.containsMatchIn(it) && "glass = false" !in it }.map { "${file.name}: ${it.trim().take(80)}" }
            }
            .toList()
        assertTrue("Chip without glass = false inside the shell layer: $offenders", offenders.isEmpty())
    }
}
