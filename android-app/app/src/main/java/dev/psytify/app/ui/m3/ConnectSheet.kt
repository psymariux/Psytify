package dev.psytify.app.ui.m3

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.ConnectAction
import dev.psytify.app.rust.ConnectDeviceItem
import dev.psytify.app.rust.ConnectDeviceKind
import dev.psytify.app.rust.ConnectPinPrompt
import dev.psytify.app.rust.ConnectSnapshot
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.RemotePlayback
import dev.psytify.app.ui.icon.Check
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.Info
import dev.psytify.app.ui.icon.Laptop
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.Refresh
import dev.psytify.app.ui.icon.Sensors
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.Smartphone
import dev.psytify.app.ui.icon.Speaker
import dev.psytify.app.ui.icon.VolumeOff
import dev.psytify.app.ui.icon.VolumeUp

/**
 * Quiet bottom sheet for Spotify-style LAN Connect: shows this device, active remote playback
 * ("In riproduzione su <device>") with volume & return-to-device controls, discovered LAN peers,
 * empty-state Wi-Fi guidance, and one-time 6-digit PIN pairing when signed out.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ConnectSheet(
    connect: ConnectSnapshot?,
    core: PsytifyCore,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val colors = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = colors.surfaceContainerLow,
        dragHandle = null,
        scrimColor = colors.scrim.copy(alpha = 0.5f),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = PsytifyLayout.S4, vertical = PsytifyLayout.S3),
            verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
        ) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "Connect",
                    style = PsytifyText.SECTION_TITLE,
                    color = colors.onSurface,
                    modifier = Modifier.weight(1f).semantics { heading() },
                )
                RoundIconButton(
                    SimpIcons.Refresh,
                    "Cerca dispositivi",
                    { core.connect(ConnectAction.Refresh) },
                    container = Color.Transparent,
                )
                RoundIconButton(
                    SimpIcons.Close,
                    "Chiudi",
                    onDismiss,
                    container = Color.Transparent,
                )
            }

            val remote = connect?.target
            val localActive = remote == null
            ThisDeviceCard(
                deviceName = connect?.deviceName ?: "Questo dispositivo",
                localActive = localActive,
                onReturnHere = { core.connect(ConnectAction.ReturnToThisDevice) },
            )

            if (remote != null) {
                RemoteTargetCard(
                    remote = remote,
                    onVolume = { level -> core.connectSetVolume(level) },
                    onToggleMute = { core.connectToggleMute() },
                    onReturnHere = { core.connect(ConnectAction.ReturnToThisDevice) },
                    onDisconnect = { core.connect(ConnectAction.Disconnect) },
                )
            }

            connect?.controlledBy?.let { controller ->
                Text(
                    "Controllato da $controller",
                    style = PsytifyText.METADATA,
                    color = colors.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = PsytifyLayout.S1),
                )
            }

            connect?.pinPrompt?.let { prompt ->
                PinPromptCard(
                    prompt = prompt,
                    onSubmit = { pin -> core.connect(ConnectAction.SubmitPin(prompt.deviceId, pin)) },
                    onCancel = { core.connect(ConnectAction.CancelPin) },
                )
            }

            val devices = connect?.devices.orEmpty()
            if (devices.isEmpty()) {
                ConnectEmptyState()
            } else {
                Text(
                    "Dispositivi sulla rete",
                    style = PsytifyText.METADATA,
                    color = colors.onSurfaceVariant,
                    modifier = Modifier.padding(top = PsytifyLayout.S1),
                )
                Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                    devices.forEach { device ->
                        ConnectDeviceRow(
                            device = device,
                            connecting = connect?.connectingTo == device.id,
                            onSelect = { core.connect(ConnectAction.SelectDevice(device.id)) },
                        )
                    }
                }
            }

            connect?.localPin?.let { pin ->
                LocalPinCard(
                    pin = pin,
                    onRegenerate = { core.connect(ConnectAction.RegeneratePin) },
                )
            }

            Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
        }
    }
}

@Composable
private fun ThisDeviceCard(
    deviceName: String,
    localActive: Boolean,
    onReturnHere: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Surface(
        shape = MoonShapes.Tile,
        color = if (localActive) colors.surfaceContainerHigh else colors.surfaceContainer,
        border = BorderStroke(1.dp, if (localActive) colors.primary else colors.outlineVariant),
        modifier = Modifier
            .fillMaxWidth()
            .clip(MoonShapes.Tile)
            .then(if (!localActive) Modifier.clickable(onClickLabel = "Riprendi su questo dispositivo", onClick = onReturnHere) else Modifier),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(PsytifyLayout.S3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
        ) {
            Icon(
                SimpIcons.Smartphone,
                contentDescription = null,
                tint = if (localActive) colors.primary else colors.onSurface,
                modifier = Modifier.size(PsytifyLayout.ICON + 2.dp),
            )
            Column(Modifier.weight(1f)) {
                Text(
                    "Questo dispositivo",
                    style = PsytifyText.TRACK_TITLE,
                    color = if (localActive) colors.primary else colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    if (localActive) "$deviceName · Riproduzione locale" else "$deviceName · Tocca per riprendere qui",
                    style = PsytifyText.METADATA,
                    color = colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun RemoteTargetCard(
    remote: RemotePlayback,
    onVolume: (Float) -> Unit,
    onToggleMute: () -> Unit,
    onReturnHere: () -> Unit,
    onDisconnect: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    var volumeDraft by remember(remote.deviceId, remote.volume) { mutableStateOf(remote.volume) }
    Surface(
        shape = MoonShapes.Tile,
        color = colors.surfaceContainerHigh,
        border = BorderStroke(1.dp, colors.primary),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            Modifier.fillMaxWidth().padding(PsytifyLayout.S3),
            verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
        ) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
            ) {
                Icon(
                    deviceIcon(remote.deviceKind),
                    contentDescription = null,
                    tint = colors.primary,
                    modifier = Modifier.size(PsytifyLayout.ICON),
                )
                Text(
                    "In riproduzione su ${remote.deviceName}",
                    style = PsytifyText.TRACK_TITLE,
                    color = colors.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            }
            val nowText = remote.track?.let { "${it.title} — ${it.artist}" } ?: "Connesso · Pronto per i comandi"
            Text(
                nowText,
                style = PsytifyText.METADATA,
                color = colors.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
            ) {
                RoundIconButton(
                    if (remote.muted || volumeDraft <= 0f) SimpIcons.VolumeOff else SimpIcons.VolumeUp,
                    if (remote.muted) "Riattiva audio remoto" else "Disattiva audio remoto",
                    onToggleMute,
                    container = Color.Transparent,
                )
                Slider(
                    value = if (remote.muted) 0f else volumeDraft,
                    onValueChange = {
                        volumeDraft = it
                        onVolume(it)
                    },
                    modifier = Modifier.weight(1f),
                )
            }
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
            ) {
                OutlinedButton(onClick = onReturnHere) {
                    Text("Riprendi qui", style = PsytifyText.BODY)
                }
                TextButton(onClick = onDisconnect) {
                    Text("Disconnetti", style = PsytifyText.BODY)
                }
            }
        }
    }
}

@Composable
private fun PinPromptCard(
    prompt: ConnectPinPrompt,
    onSubmit: (String) -> Unit,
    onCancel: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    var pin by remember(prompt.deviceId) { mutableStateOf("") }
    Surface(
        shape = MoonShapes.Tile,
        color = colors.surfaceContainer,
        border = BorderStroke(1.dp, colors.outline),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            Modifier.fillMaxWidth().padding(PsytifyLayout.S3),
            verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
        ) {
            Text("Abbina ${prompt.deviceName}", style = PsytifyText.TRACK_TITLE, color = colors.onSurface)
            Text(
                "Inserisci il PIN a 6 cifre mostrato sull'altro dispositivo.",
                style = PsytifyText.METADATA,
                color = colors.onSurfaceVariant,
            )
            OutlinedTextField(
                value = pin,
                onValueChange = { raw -> pin = raw.filter(Char::isDigit).take(6) },
                singleLine = true,
                label = { Text("PIN a 6 cifre") },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { onSubmit(pin) }),
                modifier = Modifier.fillMaxWidth(),
            )
            prompt.error?.let { err ->
                Text(err, style = PsytifyText.METADATA, color = colors.error)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                Button(onClick = { onSubmit(pin) }, enabled = pin.length == 6) {
                    Text("Connetti")
                }
                TextButton(onClick = onCancel) {
                    Text("Annulla")
                }
            }
        }
    }
}

@Composable
private fun ConnectDeviceRow(
    device: ConnectDeviceItem,
    connecting: Boolean,
    onSelect: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val status = when {
        device.connected -> "Connesso"
        connecting -> "Connessione in corso…"
        device.sameAccount && !device.requiresPin -> "Stesso account · Pronto"
        else -> "Richiede PIN"
    }
    Surface(
        shape = MoonShapes.Tile,
        color = if (device.connected) colors.surfaceContainerHigh else colors.surfaceContainer,
        border = BorderStroke(1.dp, if (device.connected) colors.primary else colors.outlineVariant),
        modifier = Modifier
            .fillMaxWidth()
            .clip(MoonShapes.Tile)
            .clickable(onClickLabel = "Connetti a ${device.name}", onClick = onSelect),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(PsytifyLayout.S3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
        ) {
            Icon(
                deviceIcon(device.kind),
                contentDescription = null,
                tint = if (device.connected) colors.primary else colors.onSurface,
                modifier = Modifier.size(PsytifyLayout.ICON),
            )
            Column(Modifier.weight(1f)) {
                Text(
                    device.name,
                    style = PsytifyText.TRACK_TITLE,
                    color = if (device.connected) colors.primary else colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    status,
                    style = PsytifyText.METADATA,
                    color = colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (device.connected) {
                Icon(
                    SimpIcons.Check,
                    contentDescription = "Connesso",
                    tint = colors.primary,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}

@Composable
private fun LocalPinCard(pin: String, onRegenerate: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val formatted = if (pin.length == 6) "${pin.substring(0, 3)} ${pin.substring(3)}" else pin
    Surface(
        shape = MoonShapes.Tile,
        color = colors.surfaceContainer,
        border = BorderStroke(1.dp, colors.outlineVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            Modifier.fillMaxWidth().padding(PsytifyLayout.S3),
            verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1),
        ) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    "PIN di abbinamento (senza account)",
                    style = PsytifyText.METADATA,
                    color = colors.onSurfaceVariant,
                )
                TextButton(onClick = onRegenerate) {
                    Text("Rigenera", style = PsytifyText.METADATA)
                }
            }
            Text(formatted, style = PsytifyText.PAGE_TITLE, color = colors.onSurface)
            Text(
                "Senza account, gli altri dispositivi sulla stessa rete Wi-Fi usano questo codice monouso.",
                style = PsytifyText.METADATA,
                color = colors.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun ConnectEmptyState() {
    val colors = MaterialTheme.colorScheme
    Column(
        Modifier.fillMaxWidth().padding(top = PsytifyLayout.S1),
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        Text(
            "Nessun altro dispositivo trovato",
            style = PsytifyText.TRACK_TITLE,
            color = colors.onSurface,
        )
        HelpRow(
            SimpIcons.Sensors,
            "Controlla il Wi-Fi",
            "Collega i dispositivi che usi alla stessa rete Wi-Fi.",
        )
        HelpRow(
            SimpIcons.PlayArrow,
            "Riproduci da un altro dispositivo",
            "Apparirà automaticamente qui.",
        )
        HelpRow(
            SimpIcons.Info,
            "Apri l'app Psytify",
            "L'app può rilevare gli altri dispositivi sulla rete locale.",
        )
    }
}

@Composable
private fun HelpRow(icon: ImageVector, title: String, body: String) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        Icon(
            icon,
            contentDescription = null,
            tint = colors.onSurfaceVariant,
            modifier = Modifier.padding(top = 2.dp).size(PsytifyLayout.ICON),
        )
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = PsytifyText.BODY, color = colors.onSurface)
            Text(body, style = PsytifyText.METADATA, color = colors.onSurfaceVariant)
        }
    }
}

private fun deviceIcon(kind: ConnectDeviceKind): ImageVector = when (kind) {
    ConnectDeviceKind.DESKTOP -> SimpIcons.Laptop
    ConnectDeviceKind.MOBILE -> SimpIcons.Smartphone
}

/**
 * Slim "In riproduzione su <device>" bar shown above the MiniPlayer/BottomBar when controlling a
 * remote device; tapping it opens [ConnectSheet].
 */
@Composable
fun RemotePlayingBar(
    deviceName: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    Surface(
        color = colors.surfaceContainerHigh,
        border = BorderStroke(1.dp, colors.primary),
        shape = MoonShapes.Tile,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = PsytifyLayout.S3, vertical = PsytifyLayout.S1)
            .clip(MoonShapes.Tile)
            .clickable(onClickLabel = "In riproduzione su $deviceName, apri Connect", onClick = onClick),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = PsytifyLayout.S3, vertical = PsytifyLayout.S2),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
        ) {
            Icon(
                SimpIcons.Speaker,
                contentDescription = null,
                tint = colors.primary,
                modifier = Modifier.size(16.dp),
            )
            Text(
                "In riproduzione su $deviceName",
                style = PsytifyText.METADATA,
                color = colors.primary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(PsytifyLayout.S1))
        }
    }
}
