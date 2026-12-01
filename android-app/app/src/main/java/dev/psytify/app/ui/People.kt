// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/FullWidthItems.kt (ArtistFullWidthItems:
// the round portrait, the name and the line under it) and ui/screen/login (the listen-together room card).
// Changes: a person of Psytify's social graph (status, the live dot, the row's buttons from the core) and
// the jam room card (code, LIVE, members, «Esci dalla jam»).
package dev.psytify.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.PsytifyM3Space
import dev.psytify.app.design.psytifyMono
import dev.psytify.app.rust.ButtonKind
import dev.psytify.app.rust.Row as PageRow
import dev.psytify.app.rust.RowAction
import dev.psytify.app.ui.icon.ContentCopy
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.m3.AccountAvatar
import dev.psytify.app.ui.m3.titleMarquee

/** The green of a live state (the reference design marks «live» with the scheme's primary; ours is lime). */
@Composable
private fun liveColor() = MaterialTheme.colorScheme.primary

/**
 * A person's row: the round avatar, the name, the status with the live dot while they listen, and
 * the row's buttons on the right (tonal for the main one, text for the rest).
 */
@Composable
fun PersonRow(row: PageRow.Person, onTap: () -> Unit, onAction: (RowAction) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onTap)
            .padding(vertical = 10.dp, horizontal = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Spacer(Modifier.width(8.dp))
        Avatar(row.avatarUrl, row.name, 48.dp)
        Column(Modifier.weight(1f).padding(start = 12.dp, end = 10.dp)) {
            Text(row.name, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, modifier = Modifier.titleMarquee())
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (row.live) {
                    Box(Modifier.size(8.dp).clip(CircleShape).background(liveColor()))
                    Spacer(Modifier.width(6.dp))
                }
                Text(row.status, style = MaterialTheme.typography.bodySmall, maxLines = 1, modifier = Modifier.titleMarquee())
            }
        }
        row.buttons.forEach { button ->
            Spacer(Modifier.width(4.dp))
            when (button.kind) {
                ButtonKind.SECONDARY -> FilledTonalButton(onClick = { onAction(button.action) }, enabled = button.enabled) {
                    Text(button.label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSecondaryContainer)
                }
                ButtonKind.GHOST -> TextButton(onClick = { onAction(button.action) }, enabled = button.enabled) {
                    Text(button.label, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
    }
}

/** A round portrait, or the initial on the tonal surface without one. */
@Composable
fun Avatar(url: String?, name: String, size: Dp = PsytifyM3Space.SHELF_AVATAR) {
    if (url != null) {
        AccountAvatar(url, size, null)
    } else {
        Box(
            Modifier.size(size).clip(CircleShape).background(MaterialTheme.colorScheme.secondaryContainer),
            contentAlignment = Alignment.Center,
        ) {
            Text(name.take(1).uppercase(), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSecondaryContainer)
        }
    }
}

/**
 * The room card of the Jam page: the code with «Copia» and `LIVE` once the room is open («Connessione
 * in corso…» before), who is there as avatars in a row, and «Esci dalla jam».
 */
@Composable
fun JamRoomCard(row: PageRow.JamRoom, onAction: (RowAction) -> Unit) {
    ElevatedCard(
        Modifier.padding(horizontal = 15.dp, vertical = 8.dp).fillMaxWidth(),
        shape = RoundedCornerShape(PsytifyM3Space.RADIUS_PANEL),
        colors = CardDefaults.elevatedCardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    ) {
        Column(Modifier.padding(20.dp)) {
            val code = row.code
            if (code == null) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                    Spacer(Modifier.width(12.dp))
                    Text("Connessione in corso…", style = MaterialTheme.typography.bodyMedium)
                }
            } else {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Codice", style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                    LiveBadge()
                }
                Spacer(Modifier.height(4.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        code,
                        style = psytifyMono(MaterialTheme.colorScheme.onSurface).copy(fontSize = MaterialTheme.typography.titleLarge.fontSize),
                        modifier = Modifier.weight(1f).semantics { contentDescription = "Codice ${code.toList().joinToString(" ")}" },
                    )
                    FilledTonalButton(onClick = { onAction(RowAction.COPY) }) {
                        Icon(SimpIcons.ContentCopy, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Copia", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSecondaryContainer)
                    }
                }
                if (row.members.isNotEmpty()) {
                    Spacer(Modifier.height(16.dp))
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        row.members.forEach { name -> Avatar(null, name, 36.dp) }
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            OutlinedButton(onClick = { onAction(RowAction.LEAVE) }) {
                Text("Esci dalla jam", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface)
            }
        }
    }
}

/** `LIVE` on the live colour: the room is open. */
@Composable
fun LiveBadge(modifier: Modifier = Modifier) {
    Box(
        modifier.clip(RoundedCornerShape(4.dp)).background(liveColor()).padding(horizontal = 6.dp, vertical = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text("LIVE", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onPrimary)
    }
}
