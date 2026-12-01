// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/login/LoginScreen.kt (the centred column
// under the logo) and ui/component/ChipGroup.kt (the chips that pick the mode).
// Changes: Psytify's own sign-in through the core (password, email code, GitHub/Google/Discord in the
// browser) instead of a WebView; outlined fields and Material buttons.
package dev.psytify.app.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.psytify.app.R
import dev.psytify.app.rust.AccountSnapshot
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.SignInMode
import dev.psytify.app.rust.SignInProvider
import dev.psytify.app.rust.SignInStep
import dev.psytify.app.rust.canSubmitSignIn
import dev.psytify.app.rust.codeChars
import dev.psytify.app.rust.handleChars
import dev.psytify.app.ui.m3.Chip

/** The column of the form, as the desktop's `SIGN_IN_W`. */
private val FORM_W = 360.dp

private val SignInProvider.label: String
    get() = when (this) {
        SignInProvider.GOOGLE -> "Google"
        SignInProvider.GIT_HUB -> "GitHub"
        SignInProvider.DISCORD -> "Discord"
    }

private val SignInProvider.mark: Int
    get() = when (this) {
        SignInProvider.GOOGLE -> R.drawable.brand_google
        SignInProvider.GIT_HUB -> R.drawable.brand_github
        SignInProvider.DISCORD -> R.drawable.brand_discord
    }

/**
 * «Accedi a Psytify»: the logo over the name and a line that follows the step; the chips Accedi / Crea un
 * account; the fields; GitHub, Google and Discord with their marks; the error under the button. The email
 * code and the wait for the browser take the place of the fields.
 *
 * The password and the code live only in their masked fields, never in saved state: on submit the
 * text is taken, the field emptied, and the text goes to the core, which wraps it in `Secret`.
 */
@Composable
fun SignInScreen(core: PsytifyCore, account: AccountSnapshot, modifier: Modifier = Modifier) {
    var mode by rememberSaveable { mutableStateOf(SignInMode.SIGN_IN) }
    var identifier by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var username by rememberSaveable { mutableStateOf("") }
    // Not saveable: a secret does not go into the activity's saved state.
    var password by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    val step = account.step
    val ready = canSubmitSignIn(mode, account, identifier, email, password.length.toUInt(), code.length.toUInt())
    // Typing again takes the shown error away, as on the desktop.
    fun typed() {
        if (account.error != null) core.dismissSignInError()
    }
    fun submit() {
        if (!ready) return
        when {
            step is SignInStep.Code -> {
                val taken = code
                code = ""
                core.submitCode(taken)
            }
            mode == SignInMode.SIGN_IN -> {
                val taken = password
                password = ""
                core.signIn(identifier, taken)
            }
            else -> {
                val taken = password
                password = ""
                core.signUp(email, username, taken)
            }
        }
    }

    Box(modifier.fillMaxWidth().verticalScroll(rememberScrollState()).imePadding(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier.widthIn(max = FORM_W).fillMaxWidth().padding(horizontal = 24.dp, vertical = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            PsytifyLogo(72.dp)
            Spacer(Modifier.height(16.dp))
            Text("Psytify", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.semantics { heading() })
            Spacer(Modifier.height(6.dp))
            val line = when {
                step is SignInStep.Code -> "Controlla la posta"
                step is SignInStep.Browser -> "Ti aspettiamo nel browser"
                mode == SignInMode.SIGN_IN -> "Accedi per ascoltare con i tuoi amici"
                else -> "Crea il tuo account"
            }
            Text(line, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
            Spacer(Modifier.height(24.dp))

            when (step) {
                is SignInStep.Browser -> Waiting(step.provider, onCancel = core::cancelSignIn)
                is SignInStep.Code -> {
                    Text("Abbiamo mandato un codice di 6 cifre a ${step.sentTo}.", style = MaterialTheme.typography.bodyMedium, modifier = Modifier.fillMaxWidth())
                    Spacer(Modifier.height(12.dp))
                    FormLine(code, { text -> code = codeChars(text); typed() }, "Codice", masked = true, keyboard = KeyboardType.NumberPassword, onSubmit = ::submit)
                    Submit("Conferma", ready, account, ::submit)
                    Spacer(Modifier.height(12.dp))
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        OutlinedButton(onClick = core::cancelSignIn, enabled = !account.busy, modifier = Modifier.weight(1f)) { Text("Indietro", style = MaterialTheme.typography.bodyMedium) }
                        OutlinedButton(onClick = core::resendCode, enabled = !account.busy, modifier = Modifier.weight(1f)) { Text("Nuovo codice", style = MaterialTheme.typography.bodyMedium) }
                    }
                }
                is SignInStep.Form -> {
                    Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        Chip(isSelected = mode == SignInMode.SIGN_IN, text = "Accedi") { mode = SignInMode.SIGN_IN; typed() }
                        Chip(isSelected = mode == SignInMode.SIGN_UP, text = "Crea un account") { mode = SignInMode.SIGN_UP; typed() }
                    }
                    Spacer(Modifier.height(12.dp))
                    if (mode == SignInMode.SIGN_IN) {
                        FormLine(identifier, { text -> identifier = text.filter { !it.isISOControl() }; typed() }, "Email o nome utente", ime = ImeAction.Next, keyboard = KeyboardType.Email)
                        Spacer(Modifier.height(8.dp))
                        FormLine(password, { text -> password = text; typed() }, "Password", masked = true, keyboard = KeyboardType.Password, onSubmit = ::submit)
                        Submit("Accedi", ready, account, ::submit)
                    } else {
                        FormLine(email, { text -> email = text.filter { !it.isWhitespace() }; typed() }, "Email", ime = ImeAction.Next, keyboard = KeyboardType.Email)
                        Spacer(Modifier.height(8.dp))
                        FormLine(username, { text -> username = handleChars(text); typed() }, "Nome utente (facoltativo)", ime = ImeAction.Next)
                        Spacer(Modifier.height(8.dp))
                        FormLine(password, { text -> password = text; typed() }, "Password (almeno 8 caratteri)", masked = true, keyboard = KeyboardType.Password, onSubmit = ::submit)
                        Submit("Crea l'account", ready, account, ::submit)
                    }
                    Spacer(Modifier.height(24.dp))
                    Text("oppure", style = MaterialTheme.typography.bodySmall)
                    Spacer(Modifier.height(12.dp))
                    listOf(SignInProvider.GIT_HUB, SignInProvider.GOOGLE, SignInProvider.DISCORD).forEach { provider ->
                        OutlinedButton(onClick = { core.signInWith(provider) }, enabled = !account.busy, modifier = Modifier.fillMaxWidth()) {
                            val tint = MaterialTheme.colorScheme.onSurface
                            Image(
                                painterResource(provider.mark),
                                contentDescription = null,
                                modifier = Modifier.size(20.dp),
                                colorFilter = ColorFilter.tint(if (account.busy) tint.copy(alpha = 0.38f) else tint),
                            )
                            Spacer(Modifier.width(10.dp))
                            Text("Continua con ${provider.label}", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface)
                        }
                        Spacer(Modifier.height(8.dp))
                    }
                }
            }
        }
    }
}

/** The primary button and, under it, the error of the last attempt. */
@Composable
private fun Submit(label: String, ready: Boolean, account: AccountSnapshot, onClick: () -> Unit) {
    Spacer(Modifier.height(16.dp))
    Button(onClick = onClick, enabled = ready, modifier = Modifier.fillMaxWidth()) {
        Text(if (account.busy) "Un momento…" else label, style = MaterialTheme.typography.labelSmall, color = androidx.compose.material3.LocalContentColor.current)
    }
    account.error?.let { error ->
        Spacer(Modifier.height(10.dp))
        Text(error, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error, modifier = Modifier.fillMaxWidth())
    }
}

/** The browser is open on the provider: the progress ring, what to do, «Annulla». */
@Composable
private fun Waiting(provider: SignInProvider, onCancel: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
        Spacer(Modifier.width(12.dp))
        Text("Continua su ${provider.label} nel browser, poi torna qui.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface)
    }
    Spacer(Modifier.height(24.dp))
    OutlinedButton(onClick = onCancel, modifier = Modifier.fillMaxWidth()) { Text("Annulla", style = MaterialTheme.typography.bodyMedium) }
}
