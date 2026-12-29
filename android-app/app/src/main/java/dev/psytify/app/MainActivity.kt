package dev.psytify.app

import android.Manifest
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.Modifier
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.ACCENT_PSYTIFY
import dev.psytify.app.design.LocalAccent
import dev.psytify.app.design.PsytifyM3Theme
import dev.psytify.app.design.accentScheme
import dev.psytify.app.design.LocalUiStyle
import dev.psytify.app.design.ThemeMode
import dev.psytify.app.rust.StyleChoice
import dev.psytify.app.playback.PlaybackService
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.ui.ClickSound
import dev.psytify.app.ui.PsytifyApp
import dev.psytify.app.ui.clickSound
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    /** Binds the media service while the activity is visible, so it exists before playback starts. */
    private var controller: ListenableFuture<MediaController>? = null
    private var notificationsAsked = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android 12+: the system splash (the mark on the near-black ground) leaves at once when the first frame is
        // drawn, without its own exit animation; the opening animation's first frame is the same picture (ui/Intro.kt).
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) splashScreen.setOnExitAnimationListener { it.remove() }
        // The canvas is always dark: light system bar icons, whatever the system theme.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        // Debug builds only (src/debug): `--es fixture NAME` shows fake social and jam views.
        DebugHooks.fixture(intent)
        // A link or share is taken once: not again when the system recreates the activity (rotation, process
        // restart: `savedInstanceState`) or brings it back from the recents (`LAUNCHED_FROM_HISTORY`), which
        // would repeat the intent that started it.
        if (savedInstanceState == null) consumeIntent(intent) else setIntent(Intent())
        ClickSound.load(this)
        setContent {
            val settings by CoreHub.settings.collectAsStateWithLifecycle()
            val style = settings?.style ?: StyleChoice.MATERIAL
            // AMOLED is the dark theme with a black page; the style reaches every screen through a local.
            val accent = settings?.accent ?: ACCENT_PSYTIFY
            PsytifyM3Theme(
                mode = if (style == StyleChoice.AMOLED) ThemeMode.AMOLED else ThemeMode.DARK,
                accent = accentScheme(accent),
            ) {
                CompositionLocalProvider(LocalUiStyle provides style, LocalAccent provides accent) {
                    Box(Modifier.clickSound(this@MainActivity), propagateMinConstraints = true) { PsytifyApp() }
                }
            }
        }
        askNotificationsAtFirstPlay()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        consumeIntent(intent)
    }

    /** Takes what [intent] carries once, then clears it so a later recreation finds nothing to repeat. */
    private fun consumeIntent(intent: Intent?) {
        val fromHistory = (intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (!fromHistory) takeShared(intent)
        setIntent(Intent())
    }

    /** Handles shared YouTube links (ACTION_SEND) and Psytify deep links (ACTION_VIEW). */
    private fun takeShared(intent: Intent?) {
        when (intent?.action) {
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)?.let(CoreHub::share)
            Intent.ACTION_VIEW -> intent.dataString?.let(CoreHub::openDeepLink)
        }
    }

    override fun onStart() {
        super.onStart()
        CoreHub.core?.setVisible(true)
        CoreHub.setMulticastActive(true)
        val token = SessionToken(this, ComponentName(this, PlaybackService::class.java))
        controller = MediaController.Builder(this, token).buildAsync()
    }

    override fun onStop() {
        controller?.let(MediaController::releaseFuture)
        controller = null
        CoreHub.setMulticastActive(false)
        // Hidden: the core saves now and stops if nothing plays for a while (psytify-mobile).
        CoreHub.core?.setVisible(false)
        super.onStop()
    }

    /**
     * Android 13+: the media and download notifications need the permission; ask when something
     * first plays or downloads, not at launch.
     */
    private fun askNotificationsAtFirstPlay() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.RESUMED) {
                if (notificationsAsked) return@repeatOnLifecycle
                val playing = CoreHub.playback.map { it?.snapshot?.state == PlayerState.Playing }
                val downloading = CoreHub.downloads.map { it.running }
                playing.combine(downloading) { play, download -> play || download }.first { it }
                notificationsAsked = true
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
            }
        }
    }
}
