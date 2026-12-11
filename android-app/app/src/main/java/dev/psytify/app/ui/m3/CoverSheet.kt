package dev.psytify.app.ui.m3

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.psytify.app.core.Covers
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.CoverPreview
import dev.psytify.app.ui.icon.AddPhotoAlternate
import dev.psytify.app.ui.icon.SimpIcons

/**
 * The picture the person chose for a playlist, before it is sent (D-026): [preview] is what the core read of
 * it, [bytes] what goes to the server on «Conferma».
 */
class CoverPick(val playlist: String, val bytes: ByteArray, val preview: CoverPreview)

/** The sheet around [CoverPreviewContent]: Material's chrome, the content is ours. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CoverPreviewSheet(pick: CoverPick, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        scrimColor = MaterialTheme.colorScheme.scrim.copy(alpha = 0.5f),
    ) {
        CoverPreviewContent(pick.preview, onConfirm = onConfirm, onCancel = onDismiss)
    }
}

/**
 * What the sheet says: the picture in the playlist art's shape (centre-cropped square, `HERO` corners: as the
 * page draws it), its format and weight in the mono line, «Annulla» and «Conferma». A format the app cannot draw
 * (AVIF, HEIC) shows a quiet tile and says the server converts it.
 */
@Composable
fun CoverPreviewContent(preview: CoverPreview, onConfirm: () -> Unit, onCancel: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val image: ImageBitmap? = remember(preview) { preview.preview?.let(Covers::bitmapOf) }
    Column(
        modifier
            .fillMaxWidth()
            .windowInsetsPadding(WindowInsets.navigationBars)
            .padding(horizontal = PhoneGutter)
            .padding(bottom = PsytifyLayout.S5),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            "Immagine della playlist",
            style = PsytifyText.SECTION_TITLE,
            color = colors.onSurface,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(PsytifyLayout.S1))
        Text(
            "Così apparirà nella libreria e nella pagina. Puoi cambiarla o toglierla quando vuoi.",
            style = PsytifyText.SECONDARY_BODY,
            color = colors.onSurfaceVariant,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(PsytifyLayout.S5))
        Box(
            Modifier
                .size(200.dp)
                .clip(MoonShapes.Hero)
                .background(colors.surfaceContainerHighest)
                .semantics { contentDescription = "Anteprima dell'immagine scelta" },
            contentAlignment = Alignment.Center,
        ) {
            if (image != null) {
                Image(image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxWidth().height(200.dp))
            } else {
                Icon(SimpIcons.AddPhotoAlternate, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(48.dp))
            }
        }
        Spacer(Modifier.height(PsytifyLayout.S3))
        MonoMeta(preview.facts)
        if (image == null) {
            Spacer(Modifier.height(PsytifyLayout.S2))
            Text(
                "Anteprima non disponibile per questo formato: il server lo converte.",
                style = PsytifyText.SECONDARY_BODY,
                color = colors.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        Spacer(Modifier.height(PsytifyLayout.S5))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3, Alignment.End)) {
            PillButton("Annulla", onClick = onCancel, filled = false)
            PillButton("Conferma", onClick = onConfirm)
        }
    }
}
