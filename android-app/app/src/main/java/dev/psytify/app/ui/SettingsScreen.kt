// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/home/SettingScreen.kt (the top bar, the
// groups, the select-one dialog with radio buttons) and ui/component/SettingItem.kt (SettingItem: title,
// subtitle, switch, the hairline between rows; SettingGroup: the small upper-case header over a rounded card).
// Changes: Psytify's settings (style, motion, quality, autoplay, sleep timer, the ten-band equalizer, downloads,
// account, updates, credits) in categories that open a sub-screen, every value from the core's snapshot and
// every change a `SettingsAction`; no settings search.
package dev.psytify.app.ui

import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import dev.psytify.app.design.ACCENT_PSYTIFY
import dev.psytify.app.design.ACCENT_SYSTEM
import dev.psytify.app.design.AccentSwatches
import dev.psytify.app.design.argbColor
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.R
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Updates
import dev.psytify.app.rust.AccountLine
import dev.psytify.app.rust.MotionChoice
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.Select
import dev.psytify.app.rust.SettingsAction
import dev.psytify.app.rust.SettingsSnapshot
import dev.psytify.app.rust.StyleChoice
import dev.psytify.app.rust.UpdateControl
import dev.psytify.app.rust.motionDetail
import dev.psytify.app.ui.icon.ArrowBackIosNew
import dev.psytify.app.ui.icon.ArrowForwardIos
import dev.psytify.app.ui.icon.Download
import dev.psytify.app.ui.icon.GraphicEq
import dev.psytify.app.ui.icon.Info
import dev.psytify.app.ui.icon.PlayCircle
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.Smartphone
import dev.psytify.app.ui.icon.Update
import dev.psytify.app.ui.icon.Album
import dev.psytify.app.ui.icon.Check
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.m3.BottomBarClearance
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.ui.m3.MonoMeta
import dev.psytify.app.ui.m3.MoonShapes
import dev.psytify.app.ui.m3.PhoneGutter
import dev.psytify.app.ui.m3.RoundIconButton
import dev.psytify.app.ui.m3.SectionTitle
import dev.psytify.app.ui.m3.DialogShape

/** A choice list open in the select-one dialog: its title, the options, what to send. */
private class Choosing(val title: String, val select: Select, val onChoose: (Int) -> Unit)

/** The settings categories, in the order the list shows them. */
internal enum class Category(val title: String, val icon: ImageVector) {
    LOOK("Aspetto", SimpIcons.Smartphone),
    PLAYBACK("Riproduzione", SimpIcons.PlayCircle),
    SOUND("Suono", SimpIcons.GraphicEq),
    DOWNLOADS("Download", SimpIcons.Download),
    ACCOUNT("Account", SimpIcons.Person),
    SYSTEM("Sistema", SimpIcons.Update),
    ABOUT("Informazioni", SimpIcons.Info),
}

/**
 * «Impostazioni», over the tab in use (the Home's menu, the Profilo tab's gear): a list of categories, each
 * opening a sub-screen of the reference design's grouped cards (back, system back too, returns to the list). Every value comes from the core's snapshot and
 * every change goes back as a `SettingsAction`; nothing is kept here but the open category, a band while it
 * is dragged and the open dialog. [startIn] opens a category first (the screenshot test of «Aspetto»).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SettingsScreen(core: PsytifyCore, onBack: () -> Unit, modifier: Modifier = Modifier, startIn: Category? = null) {
    val settings by CoreHub.settings.collectAsStateWithLifecycle()
    val system = rememberSystemMotion()
    val shown = settings
    var choosing by remember { mutableStateOf<Choosing?>(null) }
    var openName by rememberSaveable { mutableStateOf(startIn?.name) }
    val open = Category.entries.find { it.name == openName }
    BackHandler(enabled = open != null) { openName = null }
    Column(modifier.background(MaterialTheme.colorScheme.background)) {
        // A small back button, then the page's plain title (as the desktop's settings).
        Row(
            Modifier
                .fillMaxWidth()
                .windowInsetsPadding(WindowInsets.statusBars)
                .padding(start = PsytifyLayout.S3, top = PsytifyLayout.S2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RoundIconButton(
                SimpIcons.ArrowBackIosNew,
                "Indietro",
                { if (open != null) openName = null else onBack() },
                container = Color.Transparent,
                iconSize = PsytifyLayout.ICON,
            )
            if (open != null) MonoMeta("Impostazioni")
        }
        Text(
            open?.title ?: "Impostazioni",
            style = PsytifyText.PAGE_TITLE,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = PhoneGutter).padding(top = PsytifyLayout.S1, bottom = PsytifyLayout.S3).semantics { heading() },
        )
        if (shown == null) return@Column
        val send: (SettingsAction) -> Unit = { core.settings(it) }
        val choose = { title: String, select: Select, onChoose: (Int) -> Unit -> choosing = Choosing(title, select, onChoose) }
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = BottomBarClearance)) {
            when (open) {
                null -> categories(shown) { openName = it.name }
                Category.LOOK -> look(shown, system, send, choose)
                Category.PLAYBACK -> playback(shown, send, choose)
                Category.SOUND -> sound(shown, send, choose)
                Category.DOWNLOADS -> downloads(shown, send, choose)
                Category.ACCOUNT -> account(shown, send)
                Category.SYSTEM -> systemGroup(shown, core, send)
                Category.ABOUT -> about(shown)
            }
        }
    }
    choosing?.let { picking ->
        SelectDialog(picking) { choosing = null }
    }
}

/** The one-line summary under a category's title. */
private fun summary(category: Category, shown: SettingsSnapshot): String = when (category) {
    Category.LOOK -> shown.style.label(shown) + " · " + motionLabel(shown)
    Category.PLAYBACK -> shown.quality.label() + (if (shown.autoplay) " · riproduzione automatica" else "")
    Category.SOUND -> if (shown.eqEnabled) "Equalizzatore attivo · " + shown.eqPreset.label() else "Equalizzatore spento"
    Category.DOWNLOADS -> "Qualità " + shown.downloadQuality.label().lowercase()
    Category.ACCOUNT -> when (val line = shown.account) {
        is AccountLine.SignedIn -> line.text
        AccountLine.SignedOut -> "Non hai fatto l'accesso"
        AccountLine.Working -> "Accesso in corso…"
        AccountLine.Unavailable -> "Accesso non disponibile"
    }
    Category.SYSTEM -> shown.update.text
    Category.ABOUT -> shown.version
}

private fun motionLabel(shown: SettingsSnapshot): String = shown.motionOptions.getOrNull(MotionChoice.entries.indexOf(shown.motion)).orEmpty()

/** The chosen style's name. */
private fun StyleChoice.label(shown: SettingsSnapshot): String = shown.styleOptions.getOrNull(StyleChoice.entries.indexOf(this)).orEmpty()

private fun LazyListScope.categories(shown: SettingsSnapshot, onOpen: (Category) -> Unit) {
    group("categories", null) {
        Category.entries.forEach { category ->
            CategoryRow(category, summary(category, shown)) { onOpen(category) }
        }
    }
}

/** A category: its icon, the title, one line of what is set, and the arrow. */
@Composable
private fun CategoryRow(category: Category, summary: String, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = PsytifyLayout.S3)
            .clip(MoonShapes.Tile)
            .clickable(onClick = onClick)
            .padding(vertical = PsytifyLayout.S3, horizontal = PsytifyLayout.S3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(PsytifyLayout.CONTROL_LARGE).clip(CircleShape).background(MaterialTheme.colorScheme.surfaceContainerHigh),
            contentAlignment = Alignment.Center,
        ) {
            Icon(category.icon, contentDescription = null, tint = MaterialTheme.colorScheme.onSurface, modifier = Modifier.size(PsytifyLayout.ICON + 2.dp))
        }
        Spacer(Modifier.width(PsytifyLayout.S4))
        Column(Modifier.weight(1f)) {
            Text(category.title, style = PsytifyText.TRACK_TITLE.copy(fontSize = PsytifyText.BODY.fontSize * 1.07f), color = MaterialTheme.colorScheme.onSurface)
            Text(summary, style = PsytifyText.SECONDARY_BODY, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Icon(SimpIcons.ArrowForwardIos, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON_SMALL - 2.dp))
    }
}

private fun LazyListScope.look(
    shown: SettingsSnapshot,
    system: SystemMotion,
    send: (SettingsAction) -> Unit,
    choose: (String, Select, (Int) -> Unit) -> Unit,
) {
    group("look", null) {
        val styles = StyleChoice.entries
        val styleSelect = Select(shown.styleOptions, styles.indexOf(shown.style).toUInt())
        SettingItem("Stile", shown.style.label(shown) + " • " + styleDetail(shown.style), onClick = {
            choose("Stile", styleSelect) { index -> styles.getOrNull(index)?.let { send(SettingsAction.Style(it)) } }
        })
        AccentItem(shown.accent) { send(SettingsAction.Accent(it)) }
        val choices = MotionChoice.entries
        val select = Select(shown.motionOptions, choices.indexOf(shown.motion).toUInt())
        SettingItem("Riduci il movimento", motionDetail(shown.motion, system.animationsOff, system.powerSaver), onClick = {
            choose("Riduci il movimento", select) { index -> choices.getOrNull(index)?.let { send(SettingsAction.Motion(it)) } }
        })
    }
}

/** «Colore»: a row of round swatches (Psytify, Material You on Android 12+, then the fixed colours). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AccentItem(chosen: String, onChoose: (String) -> Unit) {
    val context = LocalContext.current
    val dynamic = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    val system = remember(dynamic) { if (dynamic) dynamicDarkColorScheme(context).primary else null }
    val name = when (chosen) {
        ACCENT_SYSTEM -> "Dal sistema"
        else -> AccentSwatches.firstOrNull { it.key == chosen }?.label ?: AccentSwatches.first { it.key == ACCENT_PSYTIFY }.label
    }
    val detail = if (chosen == ACCENT_PSYTIFY) {
        "$name: un accento caldo e discreto, solo dove serve."
    } else {
        "$name: tutta l'app usa questo colore."
    }
    SettingItem("Colore", detail, otherView = {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            AccentSwatches.firstOrNull { it.key == ACCENT_PSYTIFY }?.let { accent ->
                Swatch(accent.label, argbColor(accent.dark.primary), chosen == accent.key, null) { onChoose(accent.key) }
            }
            system?.let { Swatch("Dal sistema", it, chosen == ACCENT_SYSTEM, null) { onChoose(ACCENT_SYSTEM) } }
            for (accent in AccentSwatches.filter { it.key != ACCENT_PSYTIFY }) {
                Swatch(accent.label, argbColor(accent.dark.primary), chosen == accent.key, null) { onChoose(accent.key) }
            }
        }
    })
}

@Composable
private fun Swatch(label: String, fill: Color, selected: Boolean, glyph: ImageVector?, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Box(
        Modifier
            .size(44.dp)
            .border(if (selected) 2.dp else 0.dp, if (selected) scheme.onSurface else Color.Transparent, CircleShape)
            .padding(4.dp)
            .clip(CircleShape)
            .background(fill)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        when {
            selected -> Icon(SimpIcons.Check, contentDescription = null, tint = if (glyph == null) scheme.surface else scheme.onSurface, modifier = Modifier.size(22.dp))
            glyph != null -> Icon(glyph, contentDescription = null, tint = scheme.onSurfaceVariant, modifier = Modifier.size(20.dp))
        }
    }
}

/** What a style does («Moonlit» is the `MATERIAL` choice, D-017). */
private fun styleDetail(style: StyleChoice): String = when (style) {
    StyleChoice.MATERIAL -> "Nero morbido e superfici tenui: l'identità di Psytify."
    StyleChoice.AMOLED -> "Nero vero: consuma meno sugli schermi OLED."
}

private fun LazyListScope.playback(shown: SettingsSnapshot, send: (SettingsAction) -> Unit, choose: (String, Select, (Int) -> Unit) -> Unit) {
    group("playback", null) {
        SettingItem("Qualità d'ascolto", shown.quality.label() + " • " + shown.qualityDetail, onClick = {
            choose("Qualità d'ascolto", shown.quality) { send(SettingsAction.Quality(it.toUInt())) }
        })
        SettingItem(
            "Riproduzione automatica",
            "Quando la coda sta per finire, aggiunge brani dello stesso artista e simili: la musica continua da sola.",
            switch = shown.autoplay to { on: Boolean -> send(SettingsAction.Autoplay(on)) },
        )
        SettingItem(
            "Videoclip al posto della copertina",
            "Se il brano ha un videoclip ufficiale (o un video dal vivo), lo mostra dove c'è la copertina; il testo resta dov'è. " +
                "Spento, l'app non carica né riproduce alcun video e mostra sempre la copertina: risparmia dati e batteria.",
            switch = shown.videoInsteadOfLyrics to { on: Boolean -> send(SettingsAction.VideoInsteadOfLyrics(on)) },
        )
        val context = LocalContext.current
        var clicks by remember { mutableStateOf(ClickSound.enabled(context)) }
        SettingItem(
            "Suono dei pulsanti",
            "Un tocco discreto quando premi pulsanti e selezioni.",
            switch = clicks to { on: Boolean ->
                ClickSound.setEnabled(context, on)
                clicks = on
            },
        )
        SettingItem("Timer di spegnimento", shown.sleep.label(), onClick = {
            choose("Timer di spegnimento", shown.sleep) { send(SettingsAction.Sleep(it.toUInt())) }
        })
    }
}

private fun LazyListScope.sound(shown: SettingsSnapshot, send: (SettingsAction) -> Unit, choose: (String, Select, (Int) -> Unit) -> Unit) {
    group("sound", null) {
        SettingItem(
            "Equalizzatore",
            "Cambia il suono senza abbassare il volume e senza distorcere.",
            switch = shown.eqEnabled to { on: Boolean -> send(SettingsAction.EqEnabled(on)) },
        )
        SettingItem(
            "Automatico",
            "Ascolta ogni brano e corregge solo ciò che si allontana molto dal suono di un disco normale.",
            enabled = shown.eqEnabled,
            switch = shown.eqAuto to { on: Boolean -> send(SettingsAction.EqAuto(on)) },
        )
        val autoActive = shown.eqEnabled && shown.eqAuto
        SettingItem(
            "Stile",
            if (autoActive) "Automatico: sceglierne uno lo spegne" else shown.eqPreset.label(),
            onClick = {
                choose("Stile", shown.eqPreset) { index ->
                    // «Personalizzato» is not a preset: it only says the bands were moved by hand.
                    if (index < shown.eqPreset.options.size && shown.eqPreset.options[index] != "Personalizzato") {
                        send(SettingsAction.EqPreset(index.toUInt()))
                    }
                }
            },
        )
        Bands(shown, send)
    }
}

private fun LazyListScope.downloads(shown: SettingsSnapshot, send: (SettingsAction) -> Unit, choose: (String, Select, (Int) -> Unit) -> Unit) {
    group("downloads", null) {
        SettingItem("Qualità dei download", shown.downloadQuality.label() + " • " + shown.downloadDetail, onClick = {
            choose("Qualità dei download", shown.downloadQuality) { send(SettingsAction.DownloadQuality(it.toUInt())) }
        })
        SettingItem("Cartella", shown.folder)
        SettingItem("Spazio", shown.space)
    }
}

private fun LazyListScope.account(shown: SettingsSnapshot, send: (SettingsAction) -> Unit) {
    group("account", null) {
        when (val line = shown.account) {
            is AccountLine.SignedIn -> SettingItem("Account", line.text) {
                FilledTonalButton(onClick = { send(SettingsAction.SignOut) }) {
                    Text("Esci", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSecondaryContainer)
                }
            }
            AccountLine.SignedOut -> SettingItem("Account", "Non hai fatto l'accesso: puoi farlo dal Profilo.")
            AccountLine.Working -> SettingItem("Account", "Accesso in corso…")
            AccountLine.Unavailable -> SettingItem("Account", "L'accesso non è configurato in questa versione dell'app.")
        }
        shown.shareActivity?.let { on ->
            SettingItem(
                "Condividi cosa ascolti",
                "Gli amici vedono il brano in corso e gli ascolti recenti.",
                switch = on to { value: Boolean -> send(SettingsAction.ShareActivity(value)) },
            )
        }
    }
}

private fun LazyListScope.systemGroup(shown: SettingsSnapshot, core: PsytifyCore, send: (SettingsAction) -> Unit) {
    group("system", null) { UpdateRow(shown, core, send) }
}

private fun LazyListScope.about(shown: SettingsSnapshot) {
    group("about", null) {
        Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(56.dp).clip(CircleShape).background(colorResource(R.color.ic_launcher_background))) {
                Image(painterResource(R.mipmap.ic_launcher_foreground), contentDescription = null, modifier = Modifier.size(56.dp))
            }
            Spacer(Modifier.width(16.dp))
            Column {
                Text("Psytify", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
                Text(shown.version, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
    group("credits", "Crediti e licenze") {
        shown.credits.forEach { credit -> SettingItem(credit.title, credit.text, small = true) }
    }
}

/** The chosen option's label, or nothing. */
private fun Select.label(): String = chosen?.toInt()?.let { options.getOrNull(it) }.orEmpty()

/** A group of rows (D-017): an optional plain section title, then the rows on the page itself (no card, no rules). */
private fun LazyListScope.group(key: String, title: String?, content: @Composable ColumnScope.() -> Unit) {
    item(key = key) {
        Column(Modifier.padding(top = if (title == null) PsytifyLayout.S1 else PsytifyLayout.S5)) {
            if (title != null) {
                SectionTitle(title, Modifier.padding(horizontal = PhoneGutter).padding(bottom = PsytifyLayout.S1))
            }
            Column(Modifier.fillMaxWidth(), content = content)
        }
    }
}

/**
 * The reference design's `SettingItem`: the title, the subtitle, a switch on the right or a control under them;
 * a soft row with no rule between rows.
 */
@Composable
private fun SettingItem(
    title: String,
    subtitle: String,
    small: Boolean = false,
    enabled: Boolean = true,
    onClick: (() -> Unit)? = null,
    switch: Pair<Boolean, (Boolean) -> Unit>? = null,
    otherView: (@Composable () -> Unit)? = null,
) {
    val disabled = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.38f)
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = PsytifyLayout.S3)
            .clip(MoonShapes.Tile)
            .then(if (onClick != null && enabled) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(vertical = PsytifyLayout.S3, horizontal = PsytifyLayout.S3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = PsytifyText.TRACK_TITLE.copy(fontSize = PsytifyText.BODY.fontSize * 1.07f), color = if (enabled) MaterialTheme.colorScheme.onSurface else disabled)
            if (subtitle.isNotEmpty()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    subtitle,
                    style = if (small) PsytifyText.METADATA.copy(fontFamily = PsytifyText.SECONDARY_BODY.fontFamily) else PsytifyText.SECONDARY_BODY,
                    color = if (enabled) MaterialTheme.colorScheme.onSurfaceVariant else disabled,
                )
            }
            otherView?.let {
                Spacer(Modifier.height(PsytifyLayout.S4))
                it()
            }
        }
        if (switch != null) {
            Spacer(Modifier.width(PsytifyLayout.S3))
            Switch(checked = switch.first, onCheckedChange = switch.second, enabled = enabled, modifier = Modifier.semantics { contentDescription = title })
        }
    }
}

/** The reference design's select-one dialog: the radio rows, «Annulla» and «Cambia». */
@Composable
private fun SelectDialog(open: Choosing, onClose: () -> Unit) {
    var picked by remember(open) { mutableStateOf(open.select.chosen?.toInt()) }
    AlertDialog(
        onDismissRequest = onClose,
        shape = DialogShape,
        title = { Text(open.title, style = MaterialTheme.typography.titleSmall) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()).selectableGroup().padding(vertical = 6.dp)) {
                open.select.options.forEachIndexed { index, label ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .selectable(selected = picked == index, role = Role.RadioButton) { picked = index }
                            .padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = picked == index, onClick = null)
                        Spacer(Modifier.width(8.dp))
                        Text(label, style = MaterialTheme.typography.bodyMedium, maxLines = 2)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                picked?.let(open.onChoose)
                onClose()
            }) { Text("Cambia", style = MaterialTheme.typography.labelSmall) }
        },
        dismissButton = {
            TextButton(onClick = onClose) { Text("Annulla", style = MaterialTheme.typography.labelSmall) }
        },
    )
}

/**
 * «Aggiornamento»: the last check with «Controlla ora», the offer with «Scarica», the progress while the
 * package downloads, «Installa» once it is in the app's files (Android asks to confirm).
 */
@Composable
private fun UpdateRow(shown: SettingsSnapshot, core: PsytifyCore, send: (SettingsAction) -> Unit) {
    val line = shown.update
    val context = LocalContext.current
    SettingItem("Aggiornamento", line.text) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            when (val control = line.control) {
                is UpdateControl.Check -> FilledTonalButton(onClick = { send(SettingsAction.CheckUpdate) }, enabled = !control.checking) {
                    Text(if (control.checking) "Controllo…" else "Controlla ora", style = MaterialTheme.typography.bodyMedium)
                }
                UpdateControl.Download -> FilledTonalButton(onClick = { send(SettingsAction.DownloadUpdate) }) {
                    Text("Aggiorna", style = MaterialTheme.typography.bodyMedium)
                }
                is UpdateControl.Steps -> {
                    val percent = control.percent?.toInt()
                    if (percent == null) {
                        CircularProgressIndicator(Modifier.size(20.dp).semantics { contentDescription = "Download in corso" }, strokeWidth = 2.dp)
                    } else {
                        LinearProgressIndicator(
                            progress = { percent / 100f },
                            modifier = Modifier.width(160.dp).semantics { contentDescription = "$percent%" },
                        )
                    }
                }
                UpdateControl.Install -> FilledTonalButton(onClick = {
                    core.updatePackage()?.let { path -> Updates.install(context, path) }
                }) { Text("Installa", style = MaterialTheme.typography.bodyMedium) }
            }
            if (line.closable) TextButton(onClick = { send(SettingsAction.DismissUpdate) }) { Text("Non ora", style = MaterialTheme.typography.labelSmall) }
        }
    }
}

/**
 * The ten bands as vertical sliders (the zero line across): a drag or a tap moves a band at once
 * (`EqBand`), the release saves (`EqCommit`). Dimmed while the equalizer is off.
 */
@Composable
private fun Bands(shown: SettingsSnapshot, send: (SettingsAction) -> Unit) {
    val autoActive = shown.eqEnabled && shown.eqAuto
    val interactive = shown.eqEnabled && !shown.eqAuto
    Column {
        if (autoActive) {
            Text(
                "Automatico",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(horizontal = PhoneGutter).padding(top = PsytifyLayout.S2),
            )
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S4),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            shown.bands.forEachIndexed { index, band ->
                BandSlider(index, band.label, band.gainDb, band.text, shown.maxGainDb, shown.eqEnabled, interactive, send)
            }
        }
    }
}

@Composable
private fun BandSlider(
    index: Int,
    label: String,
    gain: Float,
    text: String,
    max: Float,
    lit: Boolean,
    interactive: Boolean,
    send: (SettingsAction) -> Unit,
) {
    var size by remember { mutableStateOf(IntSize.Zero) }
    var dragging by remember { mutableStateOf<Float?>(null) }
    val shownGain = if (interactive) (dragging ?: gain) else gain
    val fraction = ((shownGain + max) / (2 * max)).coerceIn(0f, 1f)
    fun gainAt(y: Float): Float {
        val height = size.height.toFloat().coerceAtLeast(1f)
        val at = (1f - y / height).coerceIn(0f, 1f)
        return -max + at * 2 * max
    }
    val colors = MaterialTheme.colorScheme
    val active = if (lit) colors.primary else colors.onSurfaceVariant.copy(alpha = 0.38f)
    val trackHeight = 140.dp
    val thumb = 16.dp
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier
                .width(28.dp)
                .height(trackHeight)
                .onSizeChanged { size = it }
                .semantics {
                    contentDescription = "Banda $label Hz"
                    stateDescription = "$text dB"
                    if (interactive) {
                        // TalkBack's adjust gestures move the band too, and save at once.
                        progressBarRangeInfo = ProgressBarRangeInfo(gain, -max..max, steps = (4 * max).toInt() - 1)
                        setProgress { value ->
                            send(SettingsAction.EqBand(index.toUInt(), value.coerceIn(-max, max)))
                            send(SettingsAction.EqCommit)
                            true
                        }
                    }
                }
                .then(
                    if (!interactive) {
                        Modifier
                    } else {
                        Modifier
                            .pointerTaps(index, max) { y -> send(SettingsAction.EqBand(index.toUInt(), gainAt(y))); send(SettingsAction.EqCommit) }
                            .pointerDrags(
                                index,
                                max,
                                onStart = { y -> dragging = gainAt(y) },
                                onEnd = {
                                    dragging = null
                                    send(SettingsAction.EqCommit)
                                },
                                onCancel = { dragging = null },
                                onDrag = { y ->
                                    val now = gainAt(y)
                                    dragging = now
                                    send(SettingsAction.EqBand(index.toUInt(), now))
                                },
                            )
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            Box(Modifier.width(4.dp).fillMaxHeight().clip(CircleShape).background(colors.surfaceContainerHighest))
            // The zero line.
            Box(Modifier.width(12.dp).height(1.dp).background(colors.outline))
            Box(Modifier.fillMaxHeight().width(thumb)) {
                Box(
                    Modifier
                        .padding(top = (trackHeight - thumb) * (1f - fraction))
                        .size(thumb)
                        .clip(CircleShape)
                        .background(active),
                )
            }
        }
        Spacer(Modifier.height(6.dp))
        Text(text, style = MaterialTheme.typography.bodySmall, color = if (lit) colors.onSurface else colors.onSurfaceVariant)
        Text(label, style = MaterialTheme.typography.bodySmall)
    }
}

private fun Modifier.pointerTaps(index: Int, max: Float, onTap: (Float) -> Unit): Modifier =
    this.then(Modifier.pointerInput(index, max) { detectTapGestures { offset -> onTap(offset.y) } })

private fun Modifier.pointerDrags(
    index: Int,
    max: Float,
    onStart: (Float) -> Unit,
    onEnd: () -> Unit,
    onCancel: () -> Unit,
    onDrag: (Float) -> Unit,
): Modifier = this.then(
    Modifier.pointerInput(index, max) {
        detectVerticalDragGestures(
            onDragStart = { offset -> onStart(offset.y) },
            onDragEnd = onEnd,
            onDragCancel = onCancel,
        ) { change, _ ->
            change.consume()
            onDrag(change.position.y)
        }
    },
)
