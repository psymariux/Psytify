// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/library/LibraryScreen.kt (the top bar with
// its actions and the chips under it) and ui/screen/home/HomeScreen.kt (the account entry).
// Changes: the «Profilo» tab of Psytify: one's own profile page from the core, or the sign-in form, or the
// username of a new account; «Impostazioni» in the bar, «Amici» and «Jam» as chips with what waits there.
package dev.psytify.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.rust.AccountSnapshot
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.Route
import dev.psytify.app.rust.SignInStep
import dev.psytify.app.rust.SocialMarks
import dev.psytify.app.rust.Tap
import dev.psytify.app.rust.handleChars
import dev.psytify.app.ui.icon.Settings
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.m3.Chip
import dev.psytify.app.ui.m3.LocalListening

/**
 * The «Profilo» tab, as the account is: signed out, the sign-in form; signed in, one's own profile
 * page (built by the bridge, `Route.Profile`), or the username to choose for a new account; while the
 * saved session is restored, the progress ring. Above all of them: «Impostazioni», «Amici» and «Jam».
 */
@Composable
fun ProfileTab(
    core: PsytifyCore,
    onTap: (Tap) -> Unit,
    onMenu: (MenuView) -> Unit,
    onOpen: (Route) -> Unit,
    onSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val account by CoreHub.account.collectAsStateWithLifecycle()
    val marks by CoreHub.marks.collectAsStateWithLifecycle()
    val now = account
    val handle = now?.handle
    val confirmed = rememberSignInDone(now)
    when {
        now != null && now.state == AccountState.SIGNED_IN && handle != null && confirmed.done == null -> PageScreen(
            rememberPage(core, Route.Profile(handle)),
            onTap,
            modifier,
            onMenu = onMenu,
            top = { item(key = "profile-ways") { Ways(marks, onOpen) } },
            corner = { SettingsButton(onSettings) },
        )
        else -> Column(modifier.background(MaterialTheme.colorScheme.background)) {
            ProfileBar(onSettings)
            Ways(marks, onOpen)
            val rest = Modifier.weight(1f)
            when {
                confirmed.done != null -> SignInSuccess(confirmed.done, confirmed.dismiss, rest)
                now == null -> Loading("Un momento…", rest)
                now.state == AccountState.UNAVAILABLE -> Message("L'accesso non è configurato in questa versione dell'app.", rest)
                now.state == AccountState.SIGNED_IN -> ChooseHandle(core, now, rest)
                signingIn(now) -> SignInScreen(core, now, rest)
                // Working, with nothing sent from the form: the saved session being resumed at start.
                else -> Loading("Riprendo l'accesso…", rest)
            }
        }
    }
}

@Composable
private fun SettingsButton(onSettings: () -> Unit) {
    IconButton(onClick = onSettings) {
        Icon(SimpIcons.Settings, contentDescription = "Impostazioni", tint = MaterialTheme.colorScheme.onSurface)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ProfileBar(onSettings: () -> Unit) {
    TopAppBar(
        title = { Text("Profilo", style = MaterialTheme.typography.titleMedium) },
        actions = { SettingsButton(onSettings) },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
        modifier = Modifier.windowInsetsPadding(WindowInsets.statusBars),
        windowInsets = WindowInsets(0, 0, 0, 0),
    )
}

/** «Amici» and «Jam» as chips, with what waits there, then the DJ and the year's Wrapped. */
@Composable
private fun Ways(marks: SocialMarks, onOpen: (Route) -> Unit) {
    val requests = marks.requests.toInt()
    val invites = marks.invites.toInt()
    val jam = when {
        marks.live -> "Jam • in corso"
        invites == 1 -> "Jam • 1 invito"
        invites > 1 -> "Jam • $invites inviti"
        else -> "Jam"
    }
    val listening = LocalListening.current
    LazyRow(
        Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = 15.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        item { Chip(isSelected = requests > 0, text = if (requests > 0) "Amici • $requests" else "Amici") { onOpen(Route.Friends) } }
        item { Chip(isSelected = marks.live || invites > 0, text = jam) { onOpen(Route.Jam) } }
        if (listening != null) {
            item { Chip(isSelected = false, text = "DJ") { listening.openDj() } }
            item { Chip(isSelected = false, text = "Wrapped") { listening.openWrapped() } }
        }
    }
}

/** The form stays on screen while it is signed out or an attempt it started is on its way. */
private fun signingIn(account: AccountSnapshot): Boolean =
    account.state == AccountState.SIGNED_OUT ||
        account.busy ||
        account.step !is SignInStep.Form

/** A wait that only the core ends (its first publication, the resumed session): the ring and what it waits for. */
@Composable
private fun Loading(text: String, modifier: Modifier) {
    Column(modifier.fillMaxWidth().padding(48.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        CircularProgressIndicator()
        Spacer(Modifier.height(16.dp))
        Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Message(text: String, modifier: Modifier) {
    Column(modifier) {
        Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(horizontal = 16.dp))
    }
}

/** A new account: the username (letters, digits and `_`) and the name shown, then «Salva». */
@Composable
private fun ChooseHandle(core: PsytifyCore, account: AccountSnapshot, modifier: Modifier) {
    var handle by rememberSaveable { mutableStateOf("") }
    var name by rememberSaveable { mutableStateOf("") }
    // In the sign-in's scroll, above the mini player, the bar and the keyboard: «Salva» stays reachable.
    SignInBackdrop(modifier) {
        Column(Modifier.widthIn(max = FORM_W).fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Scegli il nome con cui gli amici ti trovano.", style = MaterialTheme.typography.bodyMedium)
            FormLine(handle, { handle = handleChars(it) }, "Nome utente", ime = androidx.compose.ui.text.input.ImeAction.Next)
            FormLine(name, { name = it.filter { c -> !c.isISOControl() } }, "Nome visibile")
            Spacer(Modifier.height(8.dp))
            Button(
                onClick = { core.saveProfile(handle, name.ifBlank { handle }) },
                enabled = handle.length >= 3 && !account.saving,
                modifier = Modifier.fillMaxWidth(),
            ) { Text(if (account.saving) "Un momento…" else "Salva", style = MaterialTheme.typography.labelSmall, color = androidx.compose.material3.LocalContentColor.current) }
            OutlinedButton(onClick = core::signOut, modifier = Modifier.fillMaxWidth()) { Text("Esci", style = MaterialTheme.typography.bodyMedium) }
        }
    }
}
