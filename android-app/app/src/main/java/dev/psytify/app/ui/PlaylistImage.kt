package dev.psytify.app.ui

import android.content.Context
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.ui.m3.CoverPick
import dev.psytify.app.ui.m3.CoverPreviewSheet
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The largest file the server takes; one byte more is read only to know it is over. */
private const val MAX_UPLOAD_BYTES = 10 * 1024 * 1024

/**
 * A playlist's own image (D-026): «Cambia immagine» opens the system's photo picker (images only, no storage
 * permission), the core checks the file and decodes a preview, the sheet shows it, and «Conferma» hands the bytes
 * to the core, which sends them to the server. The page shows «Carico l'immagine…» and a notice says how it ended.
 * Returns what to call with the playlist's id when the button is pressed.
 */
@Composable
fun rememberPlaylistImageFlow(core: PsytifyCore): (String) -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var playlist by remember { mutableStateOf<String?>(null) }
    var pick by remember { mutableStateOf<CoverPick?>(null) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        val target = playlist
        if (uri == null || target == null) return@rememberLauncherForActivityResult
        scope.launch {
            val bytes = withContext(Dispatchers.IO) { read(context, uri) }
            if (bytes == null) {
                CoreHub.notice("Non riesco a leggere questo file.", true)
                return@launch
            }
            val preview = core.playlistCoverPreview(bytes)
            val error = preview.error
            if (error != null) CoreHub.notice(error, true) else pick = CoverPick(target, bytes, preview)
        }
    }
    pick?.let { chosen ->
        CoverPreviewSheet(
            chosen,
            onConfirm = {
                core.setPlaylistCover(chosen.playlist, chosen.bytes)
                pick = null
            },
            onDismiss = { pick = null },
        )
    }
    return { id ->
        // The image is kept with the account: without one there is nothing to choose a picture for.
        if (CoreHub.account.value?.state != AccountState.SIGNED_IN) {
            CoreHub.notice("Accedi per usare un'immagine personalizzata.", true)
        } else {
            playlist = id
            launcher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        }
    }
}

/** The file's bytes, at most one over the limit (so the core can say «pesa troppo» without the app holding more). */
private fun read(context: Context, uri: Uri): ByteArray? = try {
    context.contentResolver.openInputStream(uri)?.use { input ->
        val out = java.io.ByteArrayOutputStream()
        val chunk = ByteArray(64 * 1024)
        while (out.size() <= MAX_UPLOAD_BYTES) {
            val n = input.read(chunk)
            if (n < 0) break
            out.write(chunk, 0, n)
        }
        out.toByteArray()
    }
} catch (_: java.io.IOException) {
    null
} catch (_: SecurityException) {
    null
}
