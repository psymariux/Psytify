package dev.psytify.app.ui

import android.content.Context
import android.media.AudioAttributes
import android.media.SoundPool
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import dev.psytify.app.R

/** The press sound («Stile 1», the one of PsyStream and of the desktop), on unless turned off. */
internal object ClickSound {
    private const val PREFS = "click_sound"
    private const val KEY = "on"
    private const val VOLUME = 0.5f

    private var pool: SoundPool? = null
    private var sample = 0

    fun load(context: Context) {
        if (pool != null) return
        val attributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        pool = SoundPool.Builder().setMaxStreams(2).setAudioAttributes(attributes).build().also {
            sample = it.load(context.applicationContext, R.raw.click, 1)
        }
    }

    fun enabled(context: Context): Boolean = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEY, true)

    fun setEnabled(context: Context, on: Boolean) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean(KEY, on).apply()
    }

    fun play(context: Context) {
        if (enabled(context)) pool?.play(sample, VOLUME, VOLUME, 1, 0, 1f)
    }
}

/**
 * Put once around the app: a short press that a child took (a button, a row, a switch) sounds. A scroll, a long press
 * and a tap on empty space do not. It only watches, in the final pass: nothing is consumed here. Dialogs and bottom
 * sheets are windows of their own and stay silent.
 */
internal fun Modifier.clickSound(context: Context): Modifier = pointerInput(context) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Final)
        var moved = false
        while (true) {
            val change = awaitPointerEvent(PointerEventPass.Final).changes.firstOrNull { it.id == down.id } ?: break
            if ((change.position - down.position).getDistance() > viewConfiguration.touchSlop) moved = true
            if (!change.pressed) {
                val short = change.uptimeMillis - down.uptimeMillis < viewConfiguration.longPressTimeoutMillis
                if (change.isConsumed && short && !moved) ClickSound.play(context)
                break
            }
        }
    }
}
