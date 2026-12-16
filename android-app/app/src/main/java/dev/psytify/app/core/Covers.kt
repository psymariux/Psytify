package dev.psytify.app.core

import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.nio.ByteBuffer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async

/**
 * The textures of the covers. The core downloads (from the backend, at most six at a time) and
 * decodes them into squares of RGBA pixels; this cache only keeps the bitmaps, as the desktop's
 * `covers.rs` does. Bounded by bytes, least recently used out: an eighth of the app's heap, at least
 * [MIN_BYTES]. With 64 covers only, a Home or a long list held more covers than the cache, and the ones
 * scrolled back into view were asked again and faded in over their placeholder: the covers flickered.
 */
object Covers {
    /** Room for 128 covers of 256 x 256 at least. */
    private const val MIN_BYTES = 128 * 256 * 256 * 4
    private const val CAPACITY = 256

    private val ready = object : LruCache<String, ImageBitmap>(
        maxOf(MIN_BYTES.toLong(), Runtime.getRuntime().maxMemory() / 8).coerceAtMost(Int.MAX_VALUE.toLong()).toInt(),
    ) {
        override fun sizeOf(key: String, value: ImageBitmap): Int = value.width * value.height * 4
    }
    /** Addresses that gave no image: not asked again in this session (bounded too). */
    private val missing = LruCache<String, Unit>(4 * CAPACITY)
    private val pending = HashMap<String, Deferred<ImageBitmap?>>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** The player's artwork, up to [LARGE_SIDE] px: a few only (1 MB each). */
    private const val LARGE_CAPACITY = 6
    const val LARGE_SIDE = 512

    private val large = LruCache<String, ImageBitmap>(LARGE_CAPACITY)

    fun cached(url: String): ImageBitmap? = ready.get(url)

    fun cachedLarge(url: String): ImageBitmap? = large.get(url)

    suspend fun get(url: String): ImageBitmap? = load(url, ready, "") { CoreHub.core?.artwork(url) }

    /** The cover at up to [LARGE_SIDE] px, for the full player. */
    suspend fun getLarge(url: String): ImageBitmap? =
        load(url, large, "large:") { CoreHub.core?.artworkSide(url, LARGE_SIDE.toUInt()) }

    /** A cover the core decoded for the preview of a picked playlist image: not cached, not asked by address. */
    fun bitmapOf(cover: dev.psytify.app.rust.Cover): ImageBitmap? {
        val side = cover.side.toInt()
        if (side <= 0 || cover.rgba.size != side * side * 4) return null
        val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(cover.rgba))
        return bitmap.asImageBitmap()
    }

    private suspend fun load(
        url: String,
        cache: LruCache<String, ImageBitmap>,
        prefix: String,
        ask: suspend () -> dev.psytify.app.rust.Cover?,
    ): ImageBitmap? {
        cache.get(url)?.let { return it }
        val key = prefix + url
        if (missing.get(key) != null) return null
        val job = synchronized(pending) { pending.getOrPut(key) { scope.async { fetch(key, cache, url, ask) } } }
        return try {
            job.await()
        } finally {
            synchronized(pending) { pending.remove(key) }
        }
    }

    private suspend fun fetch(
        key: String,
        cache: LruCache<String, ImageBitmap>,
        url: String,
        ask: suspend () -> dev.psytify.app.rust.Cover?,
    ): ImageBitmap? {
        val cover = ask()
        val side = cover?.side?.toInt() ?: 0
        if (cover == null || side <= 0 || cover.rgba.size != side * side * 4) {
            missing.put(key, Unit)
            return null
        }
        // ARGB_8888 keeps its pixels as R, G, B, A bytes: the core's layout. Covers are opaque, so
        // the premultiplied format changes nothing.
        val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(cover.rgba))
        val image = bitmap.asImageBitmap()
        cache.put(url, image)
        return image
    }
}
