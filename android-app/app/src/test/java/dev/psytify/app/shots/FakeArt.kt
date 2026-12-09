package dev.psytify.app.shots

import dev.psytify.app.rust.ArtPalette
import dev.psytify.app.rust.Cover
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.sin

/**
 * Drawn covers for the screenshot tests: each address names a small picture painted pixel by pixel (no network,
 * no core), with the palette the core would extract from it.
 */
object FakeArt {
    const val SEIGAIHA = "fake://seigaiha"
    const val TRAIN = "fake://train"
    const val CANAL = "fake://canal"
    const val SPRING = "fake://spring"
    const val MIZU = "fake://mizu"
    const val LANTERNS = "fake://lanterns"
    const val FOG = "fake://fog"
    const val PORTRAIT = "fake://portrait"

    private class Picture(val palette: ArtPalette, val paint: (Float, Float) -> Int)

    private fun rgb(r: Int, g: Int, b: Int): Int = (0xFF shl 24) or (r.coerceIn(0, 255) shl 16) or (g.coerceIn(0, 255) shl 8) or b.coerceIn(0, 255)

    private fun mix(a: Int, b: Int, t: Float): Int {
        val k = t.coerceIn(0f, 1f)
        fun ch(shift: Int) = (((a shr shift) and 0xFF) * (1 - k) + ((b shr shift) and 0xFF) * k).toInt()
        return rgb(ch(16), ch(8), ch(0))
    }

    private fun palette(light: Int, vibrant: Int, dark: Int, muted: Int): ArtPalette = ArtPalette(
        dominant = muted.toUInt(),
        lightVibrant = light.toUInt(),
        vibrant = vibrant.toUInt(),
        darkVibrant = dark.toUInt(),
        lightMuted = light.toUInt(),
        muted = muted.toUInt(),
        darkMuted = dark.toUInt(),
    )

    private val pictures: Map<String, Picture> = mapOf(
        // Overlapping wave scales, teal and lilac.
        SEIGAIHA to Picture(palette(rgb(132, 214, 206), rgb(64, 168, 164), rgb(36, 70, 76), rgb(150, 128, 160))) { x, y ->
            val r = 0.125f
            val row = floor(y / (r * 0.5f))
            val shift = if (row.toInt() % 2 == 0) 0f else r
            val cx = floor((x + shift) / (2 * r)) * 2 * r + r - shift
            val cy = (row + 1) * r * 0.5f
            val d = hypot(x - cx, (y - cy) * 1f) / r
            val ring = floor(d * 5).toInt()
            when {
                d > 1f -> rgb(196, 168, 200)
                ring % 2 == 0 -> mix(rgb(92, 182, 178), rgb(40, 82, 88), d)
                else -> mix(rgb(210, 180, 214), rgb(120, 100, 140), d)
            }
        },
        // A pale green crescent over a dusk red sky and a dark field.
        TRAIN to Picture(palette(rgb(150, 230, 190), rgb(170, 70, 70), rgb(70, 24, 34), rgb(120, 60, 60))) { x, y ->
            val sky = mix(rgb(54, 20, 30), rgb(150, 70, 60), y * 1.4f)
            val disc = hypot(x - 0.48f, y - 0.4f) < 0.24f
            val bite = hypot(x - 0.56f, y - 0.33f) < 0.21f
            when {
                y > 0.74f -> mix(rgb(120, 60, 48), rgb(70, 32, 30), (y - 0.74f) * 3)
                disc && !bite -> rgb(150, 230, 190)
                else -> sky
            }
        },
        // A violet field cut by a magenta band, a lime moon.
        CANAL to Picture(palette(rgb(214, 236, 130), rgb(170, 60, 170), rgb(48, 22, 66), rgb(110, 50, 120))) { x, y ->
            val band = abs((x - 0.52f) + (y - 0.5f) * 0.42f)
            when {
                hypot(x - 0.7f, y - 0.28f) < 0.1f -> rgb(214, 236, 130)
                band < 0.13f -> mix(rgb(170, 60, 170), rgb(130, 40, 140), y)
                band < 0.135f -> rgb(220, 160, 220)
                else -> mix(rgb(40, 20, 60), rgb(66, 30, 84), x)
            }
        },
        // A spring green field, a lavender moon.
        SPRING to Picture(palette(rgb(160, 150, 240), rgb(96, 150, 60), rgb(40, 60, 28), rgb(90, 120, 70))) { x, y ->
            val band = abs((x - 0.5f) + (y - 0.5f) * 0.6f)
            when {
                hypot(x - 0.72f, y - 0.22f) < 0.1f -> rgb(160, 150, 240)
                band < 0.008f -> rgb(150, 190, 220)
                x + y * 0.6f < 0.8f -> mix(rgb(44, 64, 30), rgb(70, 110, 50), y)
                else -> mix(rgb(84, 140, 56), rgb(110, 160, 70), y)
            }
        },
        // A mint sun setting into still water, warm dusk.
        MIZU to Picture(palette(rgb(150, 236, 210), rgb(210, 110, 70), rgb(80, 30, 34), rgb(150, 80, 60))) { x, y ->
            val sky = mix(rgb(70, 26, 34), rgb(190, 110, 70), y * 1.3f)
            when {
                y < 0.6f && hypot(x - 0.5f, y - 0.4f) < 0.2f -> rgb(150, 236, 210)
                y >= 0.6f -> {
                    val ripple = sin(y * 180f) * 0.5f + 0.5f
                    val shine = (0.2f - abs(x - 0.5f)).coerceAtLeast(0f) * 5f * ripple * (1.2f - y)
                    mix(mix(rgb(150, 80, 60), rgb(60, 26, 30), (y - 0.6f) * 2.4f), rgb(150, 236, 210), shine)
                }
                else -> sky
            }
        },
        // Warm lanterns on a deep night.
        LANTERNS to Picture(palette(rgb(250, 196, 120), rgb(230, 140, 60), rgb(24, 26, 48), rgb(70, 60, 80))) { x, y ->
            val base = mix(rgb(18, 20, 40), rgb(40, 30, 60), y)
            var c = base
            for ((lx, ly) in listOf(0.25f to 0.35f, 0.55f to 0.5f, 0.78f to 0.3f, 0.4f to 0.72f)) {
                val d = hypot(x - lx, (y - ly) * 0.8f)
                if (d < 0.07f) c = rgb(250, 196, 120) else if (d < 0.2f) c = mix(c, rgb(230, 140, 60), (0.2f - d) * 2.2f)
            }
            c
        },
        // Lilac fog over a lake.
        FOG to Picture(palette(rgb(200, 190, 230), rgb(130, 110, 180), rgb(40, 36, 60), rgb(110, 100, 130))) { x, y ->
            val haze = sin(x * 9f + y * 3f) * 0.04f
            when {
                y > 0.66f + haze -> mix(rgb(70, 64, 100), rgb(30, 28, 46), (y - 0.66f) * 3)
                else -> mix(rgb(200, 190, 230), rgb(110, 100, 150), y * 1.3f + haze)
            }
        },
        // An artist portrait stand-in: a soft figure in a pale circle.
        PORTRAIT to Picture(palette(rgb(220, 200, 190), rgb(160, 110, 100), rgb(50, 40, 44), rgb(120, 100, 100))) { x, y ->
            when {
                hypot(x - 0.5f, y - 0.42f) < 0.17f -> rgb(214, 190, 176)
                hypot(x - 0.5f, (y - 1.05f) * 0.9f) < 0.42f -> rgb(50, 40, 44)
                else -> mix(rgb(160, 110, 100), rgb(90, 66, 70), y)
            }
        },
    )

    fun palette(url: String): ArtPalette? = pictures[url]?.palette

    /**
     * The cover at [url], [side] px square, as the core would hand it over (RGBA bytes). Robolectric's native
     * bitmaps read that buffer as BGRA, unlike a device, so red and blue are swapped here to draw true colours.
     */
    fun cover(url: String, side: Int = 256): Cover? {
        val picture = pictures[url] ?: return null
        val rgba = ByteArray(side * side * 4)
        for (py in 0 until side) {
            for (px in 0 until side) {
                val argb = picture.paint((px + 0.5f) / side, (py + 0.5f) / side)
                val at = (py * side + px) * 4
                rgba[at] = argb.toByte()
                rgba[at + 1] = (argb shr 8).toByte()
                rgba[at + 2] = (argb shr 16).toByte()
                rgba[at + 3] = 0xFF.toByte()
            }
        }
        return Cover(side.toUInt(), rgba)
    }
}
