// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/home/SearchScreen.kt (the search field
// above a result list) and ui/component/ListenTogetherIconButton.kt's sheet (create a room or join one by
// its code).
// Changes: «Amici» searches people by username through the core; «Jam» is the core's jam page with the
// card «Ascolta insieme» drawn here.
package dev.psytify.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.PsytifyM3Space
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.jamCodeChars
import dev.psytify.app.rust.jamCodeValid
import dev.psytify.app.rust.jamNameChars
import dev.psytify.app.rust.Row as PageRow
import dev.psytify.app.ui.icon.Search
import dev.psytify.app.ui.icon.SimpIcons

/**
 * «Amici»: the field searches people by username when submitted (an empty field clears the
 * results), then the page the core builds: people found, requests, waiting, friends.
 */
@Composable
fun FriendsScreen(
    core: PsytifyCore,
    page: OpenPage,
    onTap: (Tap) -> Unit,
    onBack: () -> Unit,
    onMenu: (MenuView) -> Unit,
    modifier: Modifier = Modifier,
) {
    var query by rememberSaveable { mutableStateOf("") }
    PageScreen(
        page,
        onTap,
        modifier,
        onBack = onBack,
        onMenu = onMenu,
        top = {
            item(key = "field") {
                TextField(
                    value = query,
                    onValueChange = { text ->
                        query = text.filter { !it.isISOControl() }
                        if (query.isBlank()) core.searchUsers("")
                    },
                    singleLine = true,
                    placeholder = { Text("Cerca per nome utente", style = MaterialTheme.typography.bodyMedium) },
                    leadingIcon = { Icon(SimpIcons.Search, contentDescription = null) },
                    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { core.searchUsers(query) }),
                    shape = RoundedCornerShape(8.dp),
                    colors = TextFieldDefaults.colors(
                        focusedIndicatorColor = Color.Transparent,
                        unfocusedIndicatorColor = Color.Transparent,
                        focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                        unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                    ),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
        },
    )
}

/** «Jam»: the page the core builds, with the card «Ascolta insieme» drawn here (its two fields). */
@Composable
fun JamScreen(
    core: PsytifyCore,
    page: OpenPage,
    onTap: (Tap) -> Unit,
    onBack: () -> Unit,
    onMenu: (MenuView) -> Unit,
    modifier: Modifier = Modifier,
) {
    PageScreen(page, onTap, modifier, onBack = onBack, onMenu = onMenu, jamStart = { row -> JamStartCard(core, row) })
}

/**
 * «Ascolta insieme»: the name to show in the room (empty: the profile's), «Crea una jam», the code
 * (six letters or digits, upper case while typed) and «Entra», lit only with a whole code; under
 * them, the error that closed the last jam and «Riprova».
 */
@Composable
private fun JamStartCard(core: PsytifyCore, row: PageRow.JamStart) {
    var name by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    fun typed() {
        if (row.failure != null) core.jamTyped()
    }
    ElevatedCard(
        Modifier.padding(horizontal = 15.dp, vertical = 8.dp).fillMaxWidth(),
        shape = RoundedCornerShape(PsytifyM3Space.RADIUS_PANEL),
        colors = CardDefaults.elevatedCardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    ) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Ascolta insieme", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
            Text(
                "Crea una jam e dai il codice agli amici: chi entra sente la stessa coda, allo stesso punto.",
                style = MaterialTheme.typography.bodyMedium,
            )
            FormLine(name, { name = jamNameChars(it); typed() }, "Il tuo nome (facoltativo)")
            Button(onClick = { core.jamCreate(name) }, modifier = Modifier.fillMaxWidth()) {
                Text("Crea una jam", style = MaterialTheme.typography.labelSmall, color = androidx.compose.material3.LocalContentColor.current)
            }
            Spacer(Modifier.height(4.dp))
            FormLine(
                code,
                { code = jamCodeChars(it); typed() },
                "Codice di 6 caratteri",
                ime = ImeAction.Go,
                capitals = true,
                onSubmit = { if (jamCodeValid(code)) core.jamJoin(code, name) },
            )
            OutlinedButton(onClick = { core.jamJoin(code, name) }, enabled = jamCodeValid(code), modifier = Modifier.fillMaxWidth()) {
                Text("Entra", style = MaterialTheme.typography.bodyMedium)
            }
            row.failure?.let { failure ->
                Text(failure, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
                if (row.retry) TextButton(onClick = { core.jamRetry(name, code) }) { Text("Riprova", style = MaterialTheme.typography.labelSmall) }
            }
        }
    }
}
