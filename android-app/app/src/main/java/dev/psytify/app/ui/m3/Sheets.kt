// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/ModalBottomSheet.kt (NowPlayingBottomSheet:
// the sheet with no drag handle of its own, the small handle card, SheetItemHeader, ActionButton,
// AddToPlaylistModalBottomSheet, EndOfModalBottomSheet; SheetSurface's flat fallback card) and
// ui/screen/library/LibraryScreen.kt (the create-playlist AlertDialog with its text field).
// Changes: the items, playlists and qualities of the «Altro» menu come from the core's `MenuView`; the
// playlist dialog is the core's `DialogView` (new, rename, delete, import by link).
package dev.psytify.app.ui.m3

import androidx.compose.animation.Crossfade
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.psytify.app.rust.DialogView
import dev.psytify.app.rust.MenuChoice
import dev.psytify.app.rust.MenuItem
import dev.psytify.app.rust.MenuView
import dev.psytify.app.ui.icon.Add
import dev.psytify.app.ui.icon.Album
import dev.psytify.app.ui.icon.ArrowBackIosNew
import dev.psytify.app.ui.icon.Check
import dev.psytify.app.ui.icon.ContentCopy
import dev.psytify.app.ui.icon.Delete
import dev.psytify.app.ui.icon.Download
import dev.psytify.app.ui.icon.DownloadForOffline
import dev.psytify.app.ui.icon.Edit
import dev.psytify.app.ui.icon.FormatListBulleted
import dev.psytify.app.ui.icon.Insights
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.PersonAdd
import dev.psytify.app.ui.icon.PlaylistAdd
import dev.psytify.app.ui.icon.QueueMusic
import dev.psytify.app.ui.icon.Sensors
import dev.psytify.app.ui.icon.Share
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.SkipNext

/**
 * A sheet over everything as the reference design opens one: no drag handle of the sheet's own, the flat card with
 * the small handle on top, the end padding for the navigation bar.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun M3Sheet(onDismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Color.Transparent,
        contentColor = Color.Transparent,
        dragHandle = null,
        scrimColor = Color.Black.copy(alpha = .5f),
        contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
    ) {
        val shape = RoundedCornerShape(topStart = 8.dp, topEnd = 8.dp)
        Card(
            Modifier.fillMaxWidth(),
            shape = shape,
            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
        ) {
            Column(Modifier.verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
                Spacer(Modifier.height(8.dp))
                Card(
                    Modifier.width(32.dp).height(4.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.outlineVariant),
                    shape = RoundedCornerShape(50),
                ) {}
                Spacer(Modifier.height(6.dp))
                content()
                Spacer(Modifier.height(10.dp))
                Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
            }
        }
    }
}

/** The track on top of the sheet: 40dp artwork, the title, the artist. */
@Composable
private fun SheetItemHeader(menu: MenuView) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 24.dp, end = 20.dp, top = 8.dp, bottom = 12.dp)
            .semantics(mergeDescendants = true) { heading() },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ArtThumb(menu.art, Modifier.size(40.dp))
        Spacer(Modifier.width(14.dp))
        Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(menu.title, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (menu.subtitle.isNotBlank()) {
                Text(menu.subtitle, style = MaterialTheme.typography.bodySmall, maxLines = 1, modifier = Modifier.titleMarquee())
            }
        }
    }
}

/** The reference design's `ActionButton`: the icon in its 48dp cell, the label; greyed out when disabled. */
@Composable
fun ActionButton(
    icon: ImageVector?,
    text: String,
    enabled: Boolean = true,
    checked: Boolean = false,
    textColor: Color? = null,
    onClick: () -> Unit,
) {
    val content = MaterialTheme.colorScheme.onSurface
    val disabled = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.38f)
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = enabled, onClick = onClick)
            .semantics { if (checked) stateDescription = "selezionato" }
            .padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (icon != null) Icon(icon, contentDescription = null, tint = if (enabled) content else disabled, modifier = Modifier.size(24.dp))
        }
        Text(
            text,
            style = MaterialTheme.typography.titleSmall,
            color = if (enabled) textColor ?: content else disabled,
            modifier = Modifier.weight(1f).padding(start = 10.dp),
        )
        if (checked) Icon(SimpIcons.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
    }
}

private fun MenuItem.icon(): ImageVector = when (choice) {
    is MenuChoice.PlayNext -> SimpIcons.SkipNext
    is MenuChoice.Enqueue -> SimpIcons.QueueMusic
    is MenuChoice.Radio -> SimpIcons.Sensors
    is MenuChoice.ShowPlaylists -> SimpIcons.PlaylistAdd
    is MenuChoice.NewPlaylist -> SimpIcons.Add
    is MenuChoice.AddTo -> SimpIcons.FormatListBulleted
    is MenuChoice.RemoveFromPlaylist -> SimpIcons.Delete
    is MenuChoice.GoToArtist -> SimpIcons.Person
    is MenuChoice.GoToAlbum -> SimpIcons.Album
    is MenuChoice.ToggleFollow -> if (on) SimpIcons.Check else SimpIcons.PersonAdd
    is MenuChoice.ToggleExcludeTaste -> if (on) SimpIcons.Check else SimpIcons.Insights
    is MenuChoice.Copy -> SimpIcons.ContentCopy
    is MenuChoice.Share -> SimpIcons.Share
    is MenuChoice.Download -> SimpIcons.Download
    is MenuChoice.ShowQualities -> SimpIcons.DownloadForOffline
    is MenuChoice.DownloadAs -> SimpIcons.Download
    is MenuChoice.RemoveDownload -> SimpIcons.Delete
    is MenuChoice.OpenPlaylist -> SimpIcons.FormatListBulleted
    is MenuChoice.RenamePlaylist -> SimpIcons.Edit
    is MenuChoice.DeletePlaylist -> SimpIcons.Delete
}

/**
 * The «Altro» sheet of a track, as the bridge decided it: the track on top, then the items. «Aggiungi
 * a una playlist» and «Scarica in…» show their lists in place of the items, with a way back.
 */
@Composable
fun TrackSheet(menu: MenuView, onChoose: (MenuChoice) -> Unit, onDismiss: () -> Unit) {
    var list by remember(menu.id) { mutableStateOf(0) }
    M3Sheet(onDismiss) {
        SheetItemHeader(menu)
        Crossfade(list, label = "menu") { shown ->
            Column {
                when (shown) {
                    1 -> {
                        androidx.activity.compose.BackHandler { list = 0 }
                        ActionButton(SimpIcons.ArrowBackIosNew, "Indietro") { list = 0 }
                        ActionButton(SimpIcons.Add, "Nuova playlist…") { onChoose(MenuChoice.NewPlaylist) }
                        menu.playlists.forEach { playlist ->
                            ActionButton(SimpIcons.FormatListBulleted, playlist.name, checked = playlist.has) { onChoose(MenuChoice.AddTo(playlist.id)) }
                        }
                    }
                    2 -> {
                        androidx.activity.compose.BackHandler { list = 0 }
                        ActionButton(SimpIcons.ArrowBackIosNew, "Indietro") { list = 0 }
                        menu.qualities.forEach { quality ->
                            ActionButton(SimpIcons.Download, quality.label, checked = quality.on) { onChoose(MenuChoice.DownloadAs(quality.quality)) }
                        }
                    }
                    else -> menu.items.forEach { item ->
                        val destructive = item.choice is MenuChoice.RemoveFromPlaylist || item.choice is MenuChoice.RemoveDownload || item.choice is MenuChoice.DeletePlaylist
                        ActionButton(
                            item.icon(),
                            item.label,
                            enabled = item.enabled,
                            checked = item.on && (item.choice is MenuChoice.ToggleFollow || item.choice is MenuChoice.ToggleExcludeTaste),
                            textColor = if (destructive) MaterialTheme.colorScheme.error else null,
                        ) {
                            when (item.choice) {
                                is MenuChoice.ShowPlaylists -> list = 1
                                is MenuChoice.ShowQualities -> list = 2
                                else -> onChoose(item.choice)
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * A playlist dialog as the bridge built it (new, rename, delete, import by link): the reference design's AlertDialog
 * with the text field, the proposed text selected; the keyboard's «done» confirms. The core cleans it.
 */
@Composable
fun PlaylistDialog(dialog: DialogView, onConfirm: (String?) -> Unit, onCancel: () -> Unit) {
    var text by remember(dialog.id) {
        val first = dialog.field.orEmpty()
        mutableStateOf(TextFieldValue(first, TextRange(0, first.length)))
    }
    val confirm = { onConfirm(dialog.field?.let { text.text }) }
    AlertDialog(
        onDismissRequest = onCancel,
        shape = DialogShape,
        title = { Text(dialog.title, style = MaterialTheme.typography.titleSmall) },
        text = {
            Column {
                dialog.hint?.let { hint -> Text(hint, style = MaterialTheme.typography.bodyMedium) }
                if (dialog.field != null) {
                    val focus = remember { FocusRequester() }
                    LaunchedEffect(dialog.id) { focus.requestFocus() }
                    OutlinedTextField(
                        value = text,
                        onValueChange = { text = it },
                        singleLine = true,
                        label = { Text(dialog.fieldLabel(), style = MaterialTheme.typography.bodySmall) },
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { confirm() }),
                        modifier = Modifier.fillMaxWidth().padding(top = 12.dp).focusRequester(focus),
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = confirm) {
                Text(
                    dialog.confirm,
                    style = MaterialTheme.typography.labelSmall,
                    color = if (dialog.destructive) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { Text("Annulla", style = MaterialTheme.typography.labelSmall) }
        },
    )
}

private fun DialogView.fieldLabel(): String = "Nome della playlist"

/** What the Library and Cerca say while the core reads a pasted playlist (the desktop's text). */
private const val READING_LINK = "Leggo la playlist e cerco i brani nel catalogo…"

/**
 * «Importa playlist»: the pasted link of a Spotify, YouTube, Deezer or SoundCloud playlist. [onImport]
 * returns why it was not sent (the dialog stays open with the reason) or null: the core then saves the
 * playlist one track at a time and says how far it is with its notices.
 */
@Composable
fun ImportPlaylistDialog(link: String, onImport: (String) -> String?, onClose: () -> Unit) {
    var text by remember { mutableStateOf(link) }
    var problem by remember { mutableStateOf<String?>(null) }
    val send = {
        val reason = onImport(text)
        if (reason == null) {
            dev.psytify.app.core.CoreHub.notice(
                if (dev.psytify.app.rust.playableVideo(text)) "Apro il video…" else READING_LINK,
                false,
            )
            onClose()
        } else {
            problem = reason
        }
    }
    AlertDialog(
        onDismissRequest = onClose,
        shape = DialogShape,
        title = { Text("Importa playlist", style = MaterialTheme.typography.titleSmall) },
        text = {
            Column {
                Text("Incolla il link di una playlist di Spotify, YouTube, Deezer o SoundCloud, o di un video di YouTube da riprodurre.", style = MaterialTheme.typography.bodyMedium)
                val focus = remember { FocusRequester() }
                LaunchedEffect(Unit) { if (link.isEmpty()) focus.requestFocus() }
                OutlinedTextField(
                    value = text,
                    onValueChange = {
                        text = it.filter { c -> !c.isISOControl() }
                        problem = null
                    },
                    singleLine = true,
                    isError = problem != null,
                    label = { Text("Link", style = MaterialTheme.typography.bodySmall) },
                    supportingText = problem?.let { reason -> { Text(reason, color = MaterialTheme.colorScheme.error) } },
                    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { send() }),
                    modifier = Modifier.fillMaxWidth().padding(top = 12.dp).focusRequester(focus),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = send, enabled = text.isNotBlank()) { Text("Importa", style = MaterialTheme.typography.labelSmall) }
        },
        dismissButton = {
            TextButton(onClick = onClose) { Text("Annulla", style = MaterialTheme.typography.labelSmall) }
        },
    )
}

/** The corner of a dialog: Material's own 28 dp. */
val DialogShape = RoundedCornerShape(28.dp)
