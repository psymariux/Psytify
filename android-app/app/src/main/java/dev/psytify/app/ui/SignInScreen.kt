// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/login/LoginScreen.kt (the centred column
// under the logo) and ui/component/ChipGroup.kt (the pills that pick the mode).
// Changes: Psytify's own sign-in through the core (password, email code, GitHub/Google/Discord in the
// browser) instead of a WebView; Material 3 filled fields, segmented tabs, the brand on the flat page and the
// confirmation (no glow, D-019).
package dev.psytify.app.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.psytify.app.R
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyShape
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.ui.m3.BottomBarFade
import dev.psytify.app.ui.m3.LocalBottomOverlay
import dev.psytify.app.ui.m3.PhoneGutter
import dev.psytify.app.rust.AccountSnapshot
import dev.psytify.app.rust.AccountState
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.SignInMode
import dev.psytify.app.rust.SignInProvider
import dev.psytify.app.rust.SignInStep
import dev.psytify.app.rust.canSubmitSignIn
import dev.psytify.app.rust.codeChars
import dev.psytify.app.rust.handleChars
import kotlinx.coroutines.delay

/** The card's width, as the desktop's `CARD_W`. */
internal val FORM_W = 400.dp

/**
 * A button that cannot be pressed yet: Material's own disabled look (38 % of the text colour on a 12 % wash) falls to
 * about 2:1 on the dark page. This one keeps its label at AA on a plain raised surface and still reads as off,
 * because the enabled button is the accent's fill.
 */
internal class OffColors(val container: Color, val content: Color)

internal fun offColors(scheme: ColorScheme): OffColors = OffColors(scheme.surfaceContainerHighest, scheme.onSurfaceVariant)

/** The primary button's colours: the accent while it can be pressed, [offColors] while it cannot. */
@Composable
private fun primaryButtonColors(): ButtonColors {
    val scheme = MaterialTheme.colorScheme
    val off = offColors(scheme)
    return ButtonDefaults.buttonColors(disabledContainerColor = off.container, disabledContentColor = off.content)
}

/**
 * Why «Accedi», «Crea l'account» or «Conferma» is still off, in the person's words; null when it can be pressed or
 * a request is on its way. The Rust rule (`can_submit_sign_in`) decides; this only names what is missing.
 */
internal fun missingHint(mode: SignInMode, step: SignInStep, identifier: String, email: String, passwordChars: Int, codeChars: Int): String? = when (step) {
    is SignInStep.Browser -> null
    is SignInStep.Code -> if (codeChars < 6) "Scrivi le 6 cifre del codice." else null
    is SignInStep.Form -> when (mode) {
        SignInMode.SIGN_IN -> when {
            identifier.isBlank() && passwordChars == 0 -> "Scrivi l'email o il nome utente e la password."
            identifier.isBlank() -> "Scrivi l'email o il nome utente."
            passwordChars == 0 -> "Scrivi la password."
            else -> null
        }
        SignInMode.SIGN_UP -> when {
            !email.contains('@') -> "Scrivi un'email valida."
            passwordChars < 8 -> "La password deve avere almeno 8 caratteri."
            else -> null
        }
    }
}

/** A text button that, off, keeps its label legible (see [offColors]). */
@Composable
private fun quietTextColors() = ButtonDefaults.textButtonColors(disabledContentColor = offColors(MaterialTheme.colorScheme).content)

/** How long the confirmation stays before the screen is left by itself, as the desktop's `CONFIRM_MS`. */
private const val CONFIRM_MS = 1600L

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

/** Material icons of the fields (24 dp paths), built once. */
private fun pathIcon(name: String, data: String): ImageVector =
    ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
        .addPath(addPathNodes(data), fill = SolidColor(Color.Black))
        .build()

private val MailIcon = pathIcon("mail", "M20 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V6c0-1.1-.9-2-2-2zm0 4l-8 5-8-5V6l8 5 8-5v2z")
private val LockIcon = pathIcon("lock", "M18 8h-1V6c0-2.76-2.24-5-5-5S7 3.24 7 6v2H6c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V10c0-1.1-.9-2-2-2zm-6 9c-1.1 0-2-.9-2-2s.9-2 2-2 2 .9 2 2-.9 2-2 2zm3.1-9H8.9V6c0-1.71 1.39-3.1 3.1-3.1 1.71 0 3.1 1.39 3.1 3.1v2z")
private val PersonIcon = pathIcon("person", "M12 12c2.21 0 4-1.79 4-4s-1.79-4-4-4-4 1.79-4 4 1.79 4 4 4zm0 2c-2.67 0-8 1.34-8 4v2h16v-2c0-2.66-5.33-4-8-4z")
private val ShieldIcon = pathIcon("shield", "M12 1L3 5v6c0 5.55 3.84 10.74 9 12 5.16-1.26 9-6.45 9-12V5l-9-4zm-2 16l-4-4 1.41-1.41L10 14.17l6.59-6.59L18 9l-8 8z")
private val ErrorIcon = pathIcon("error", "M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-2h2v2zm0-4h-2V7h2v6z")

/** Set by the form when the person starts an attempt: only then is the arrival of the session a sign-in. */
private var attempted by mutableStateOf(false)

/** The confirmation on screen: who was signed in. */
@Stable
class SignInDone(val greeting: String, val name: String, val avatarUrl: String?)

/** What `rememberSignInDone` hands back: the confirmation (while it shows) and how to end it. */
class SignInDoneState(val done: SignInDone?, val dismiss: () -> Unit)

/**
 * Holds the confirmation from the moment the session becomes signed in, after an attempt made on the
 * form, for `CONFIRM_MS` (a one-shot delay, nothing runs while it is not showing) or until «Continua».
 */
@Composable
fun rememberSignInDone(account: AccountSnapshot?): SignInDoneState {
    var done by remember { mutableStateOf<SignInDone?>(null) }
    val state = account?.state
    LaunchedEffect(state) {
        if (account != null && state == AccountState.SIGNED_IN && attempted) {
            attempted = false
            val name = account.name?.takeIf { it.isNotBlank() } ?: account.handle.orEmpty()
            done = SignInDone(if (name.isBlank()) "Ciao" else "Ciao $name", name, account.avatarUrl)
        }
    }
    LaunchedEffect(done) {
        if (done != null) {
            delay(CONFIRM_MS)
            done = null
        }
    }
    return SignInDoneState(done) { done = null }
}

/**
 * «Accedi a Psytify»: the logo and the wordmark on the flat page (no glow), a line that follows the step; one
 * card with the segmented tabs Accedi / Crea un account, filled rounded fields with icons, the large
 * primary button, and GitHub, Google and Discord as tonal buttons; the error inline under the button. The
 * email code and the wait for the browser take the place of the fields.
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
    val hint = missingHint(mode, step, identifier, email, password.length, code.length)
    // Typing again takes the shown error away, as on the desktop.
    fun typed() {
        if (account.error != null) core.dismissSignInError()
    }
    fun submit() {
        if (!ready) return
        attempted = true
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

    SignInBackdrop(modifier) {
        Column(
            Modifier.widthIn(max = FORM_W).fillMaxWidth().padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S5),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            val line = when {
                step is SignInStep.Code -> "Controlla la posta"
                step is SignInStep.Browser -> "Ti aspettiamo nel browser"
                mode == SignInMode.SIGN_IN -> "Accedi per ascoltare con i tuoi amici"
                else -> "Crea il tuo account"
            }
            Brand(line)
            Spacer(Modifier.height(24.dp))
            Card {
                when (step) {
                    is SignInStep.Browser -> Waiting(step.provider, account, onCancel = core::cancelSignIn)
                    is SignInStep.Code -> {
                        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                            Badge { Icon(MailIcon, null, Modifier.size(30.dp), tint = MaterialTheme.colorScheme.onPrimaryContainer) }
                            Spacer(Modifier.height(14.dp))
                            Text(
                                "Abbiamo mandato un codice di 6 cifre a ${step.sentTo}.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                textAlign = TextAlign.Center,
                            )
                        }
                        Spacer(Modifier.height(16.dp))
                        AuthField(code, { text -> code = codeChars(text); typed() }, "Codice di 6 cifre", ShieldIcon, masked = true, keyboard = KeyboardType.NumberPassword, onSubmit = ::submit)
                        Submit("Conferma", ready, account, hint, ::submit)
                        Spacer(Modifier.height(8.dp))
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = core::cancelSignIn, enabled = !account.busy, modifier = Modifier.weight(1f), colors = quietTextColors()) { Text("Indietro") }
                            TextButton(onClick = core::resendCode, enabled = !account.busy, modifier = Modifier.weight(1f), colors = quietTextColors()) { Text("Invia di nuovo") }
                        }
                    }
                    is SignInStep.Form -> {
                        Segmented(
                            listOf("Accedi", "Crea un account"),
                            selected = if (mode == SignInMode.SIGN_IN) 0 else 1,
                            enabled = !account.busy,
                        ) { ix ->
                            mode = if (ix == 0) SignInMode.SIGN_IN else SignInMode.SIGN_UP
                            typed()
                        }
                        Spacer(Modifier.height(16.dp))
                        if (mode == SignInMode.SIGN_IN) {
                            AuthField(identifier, { text -> identifier = text.filter { !it.isISOControl() }; typed() }, "Email o nome utente", PersonIcon, ime = ImeAction.Next, keyboard = KeyboardType.Email)
                            Spacer(Modifier.height(12.dp))
                            AuthField(password, { text -> password = text; typed() }, "Password", LockIcon, masked = true, keyboard = KeyboardType.Password, onSubmit = ::submit)
                            Submit("Accedi", ready, account, hint, ::submit)
                        } else {
                            AuthField(email, { text -> email = text.filter { !it.isWhitespace() }; typed() }, "Email", MailIcon, ime = ImeAction.Next, keyboard = KeyboardType.Email)
                            Spacer(Modifier.height(12.dp))
                            AuthField(username, { text -> username = handleChars(text); typed() }, "Nome utente (facoltativo)", PersonIcon, ime = ImeAction.Next)
                            Spacer(Modifier.height(12.dp))
                            AuthField(password, { text -> password = text; typed() }, "Password, almeno 8 caratteri", LockIcon, masked = true, keyboard = KeyboardType.Password, onSubmit = ::submit)
                            Submit("Crea l'account", ready, account, hint, ::submit)
                            Spacer(Modifier.height(8.dp))
                            Text("Ti mandiamo un codice per confermare l'email.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.fillMaxWidth())
                        }
                        Spacer(Modifier.height(20.dp))
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Box(Modifier.weight(1f).height(1.dp).background(MaterialTheme.colorScheme.outlineVariant))
                            Text("oppure continua con", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Box(Modifier.weight(1f).height(1.dp).background(MaterialTheme.colorScheme.outlineVariant))
                        }
                        Spacer(Modifier.height(16.dp))
                        Providers(enabled = !account.busy) { provider ->
                            attempted = true
                            core.signInWith(provider)
                        }
                    }
                }
            }
            Spacer(Modifier.height(20.dp))
            Text(
                "Catalogo e ascolto restano liberi anche senza account.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
    }
}

/**
 * The confirmation after a sign-in: a check that draws itself (a cut with reduced motion), «Accesso
 * effettuato», «Ciao NOME» with the avatar and «Continua»; `rememberSignInDone` ends it by itself.
 */
@Composable
fun SignInSuccess(done: SignInDone, onContinue: () -> Unit, modifier: Modifier = Modifier) {
    SignInBackdrop(modifier) {
        Column(
            Modifier.widthIn(max = FORM_W).fillMaxWidth().padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S5),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Brand("Benvenuto in Psytify")
            Spacer(Modifier.height(24.dp))
            Card {
                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                    CheckMark(88.dp)
                    Spacer(Modifier.height(16.dp))
                    Text(
                        "Accesso effettuato",
                        style = MaterialTheme.typography.headlineSmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.semantics { heading() },
                    )
                    Spacer(Modifier.height(16.dp))
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Avatar(done.avatarUrl, done.name, 48.dp)
                        Text(done.greeting, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    Spacer(Modifier.height(24.dp))
                    Button(onClick = onContinue, modifier = Modifier.fillMaxWidth().height(52.dp), shape = CircleShape) {
                        Text("Continua", style = MaterialTheme.typography.labelLarge, color = LocalContentColor.current)
                    }
                }
            }
        }
    }
}

/**
 * The screen's background: the plain `background` plane (an account screen is Quiet, D-015) and a scroll. The form
 * sits in the middle of the screen when it fits (a column at least as tall as the viewport, centred), and scrolls
 * from the top when it does not (a small screen, the keyboard up).
 *
 * The viewport ends above whichever is taller: what covers the bottom of the shell (the mini player, the bar and the
 * gesture area, [LocalBottomOverlay]) or the keyboard. Both reach the screen's bottom edge, so the larger one is the
 * room to leave (the keyboard covers the bar while it is up). Without it the last controls («Accedi», GitHub, Google,
 * Discord) sat under the mini player and the bar, where a tap reached the player instead and no scroll could lift
 * them. A smaller viewport also lets the scroll keep the focused field in view as the keyboard rises.
 *
 * The viewport's last stretch lies under the bar's fade, so the form dissolves into the bar as every other page does
 * (no cut edge, no empty band); the column keeps that much room at its end, so scrolled to the end the last control
 * rests above the fade.
 */
@Composable
internal fun SignInBackdrop(modifier: Modifier, content: @Composable () -> Unit) {
    val covered = LocalBottomOverlay.current
    val overlay = WindowInsets(bottom = covered)
    val fadeRoom = if (covered > 0.dp) BottomBarFade else 0.dp
    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .windowInsetsPadding(WindowInsets.ime.union(overlay).only(WindowInsetsSides.Bottom)),
    ) {
        val viewport = maxHeight
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            Box(
                Modifier.fillMaxWidth().heightIn(min = viewport).padding(bottom = fadeRoom),
                contentAlignment = Alignment.Center,
            ) { content() }
        }
    }
}

/** The logo, the wordmark and the line under it. */
@Composable
private fun Brand(line: String) {
    PsytifyLogo(88.dp)
    Spacer(Modifier.height(10.dp))
    Text(
        "Psytify",
        style = PsytifyText.PAGE_TITLE,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.semantics { heading() },
    )
    Spacer(Modifier.height(6.dp))
    Text(line, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
}

/** The card the form lives in. */
@Composable
private fun Card(content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(PsytifyShape.HERO)).background(MaterialTheme.colorScheme.surfaceContainer).padding(20.dp),
    ) { content() }
}

/** A round tonal badge with an icon or a progress ring, the head of the code and browser steps. */
@Composable
private fun Badge(content: @Composable () -> Unit) {
    Box(
        Modifier.size(64.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer),
        contentAlignment = Alignment.Center,
    ) { content() }
}

/** Tabs as one pill: the selected one a `secondaryContainer` capsule in a `surfaceContainerHigh` track. */
@Composable
private fun Segmented(labels: List<String>, selected: Int, enabled: Boolean, onSelect: (Int) -> Unit) {
    // At least 48 dp, taller when a label needs a second line (large text): a label is never cut.
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .height(IntrinsicSize.Min)
            .clip(CircleShape)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .padding(4.dp)
            .selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        labels.forEachIndexed { ix, label ->
            val on = ix == selected
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(CircleShape)
                    .background(if (on) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                    .selectable(selected = on, enabled = enabled, role = Role.Tab, onClick = { onSelect(ix) }),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label,
                    style = MaterialTheme.typography.labelLarge,
                    color = if (on) MaterialTheme.colorScheme.onSecondaryContainer else MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.padding(horizontal = PsytifyLayout.S2, vertical = PsytifyLayout.S1),
                )
            }
        }
    }
}

/** A filled rounded one-line field with its icon; a masked one shows dots and never suggests or remembers. */
@Composable
private fun AuthField(
    value: String,
    onValue: (String) -> Unit,
    label: String,
    icon: ImageVector,
    ime: ImeAction = ImeAction.Done,
    masked: Boolean = false,
    keyboard: KeyboardType = KeyboardType.Text,
    onSubmit: (() -> Unit)? = null,
) {
    TextField(
        value = value,
        onValueChange = onValue,
        singleLine = true,
        // What is typed in the primary text colour: the theme's body style is the secondary one.
        textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
        placeholder = { Text(label, style = MaterialTheme.typography.bodyMedium) },
        leadingIcon = { Icon(icon, contentDescription = null) },
        shape = CircleShape,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
            disabledIndicatorColor = Color.Transparent,
        ),
        visualTransformation = if (masked) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.None,
            autoCorrectEnabled = false,
            keyboardType = keyboard,
            imeAction = ime,
        ),
        // Only a field that sends the form takes the keyboard's action: with `onAny` set on every field the «Avanti»
        // key of the first ones did nothing (the default, moving to the next field, is replaced by the handler).
        keyboardActions = if (onSubmit != null) KeyboardActions(onAny = { onSubmit() }) else KeyboardActions.Default,
        modifier = Modifier.fillMaxWidth(),
    )
}

/** The primary button (a spinner while a request is on its way) and, under it, the error of the last attempt. */
@Composable
private fun Submit(label: String, ready: Boolean, account: AccountSnapshot, hint: String?, onClick: () -> Unit) {
    Spacer(Modifier.height(16.dp))
    Button(
        onClick = onClick,
        enabled = ready && !account.busy,
        modifier = Modifier.fillMaxWidth().height(52.dp),
        shape = CircleShape,
        colors = primaryButtonColors(),
    ) {
        if (account.busy) {
            CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = LocalContentColor.current)
            Spacer(Modifier.width(10.dp))
        }
        Text(if (account.busy) "Un momento…" else label, style = MaterialTheme.typography.labelLarge, color = LocalContentColor.current)
    }
    // Why it is off, until the error of an attempt takes the place.
    if (!ready && !account.busy && account.error == null && hint != null) {
        Spacer(Modifier.height(8.dp))
        Text(hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.fillMaxWidth())
    }
    account.error?.let { error ->
        Spacer(Modifier.height(12.dp))
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(PsytifyShape.TILE)).background(MaterialTheme.colorScheme.errorContainer).padding(horizontal = 14.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Icon(ErrorIcon, contentDescription = null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onErrorContainer)
            Text(error, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onErrorContainer)
        }
    }
}

/** The providers' buttons: their mark, a gap, and the padding at each side. */
private val MARK = 18.dp
private val MARK_GAP = 6.dp
private val PROVIDER_PAD = 6.dp
private val PROVIDER_GAP = 8.dp

/**
 * GitHub, Google and Discord. In one row when the three full names fit (measured at the font size in use); otherwise
 * one under the other at full width, «Continua con GitHub» and so on. A name is never cut.
 */
@Composable
private fun Providers(enabled: Boolean, onChoose: (SignInProvider) -> Unit) {
    val providers = listOf(SignInProvider.GIT_HUB, SignInProvider.GOOGLE, SignInProvider.DISCORD)
    val style = MaterialTheme.typography.labelMedium
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val each = (maxWidth - PROVIDER_GAP * 2) / 3
        val fits = providers.all { provider ->
            val label = with(density) { measurer.measure(provider.label, style, softWrap = false, maxLines = 1).size.width.toDp() }
            // A dp of slack: the measure is rounded to pixels.
            PROVIDER_PAD * 2 + MARK + MARK_GAP + label + 1.dp <= each
        }
        if (fits) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PROVIDER_GAP)) {
                providers.forEach { provider ->
                    ProviderButton(provider, provider.label, enabled, Modifier.weight(1f).height(48.dp), PaddingValues(horizontal = PROVIDER_PAD)) { onChoose(provider) }
                }
            }
        } else {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(PROVIDER_GAP)) {
                providers.forEach { provider ->
                    ProviderButton(
                        provider,
                        "Continua con ${provider.label}",
                        enabled,
                        Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        PaddingValues(horizontal = PsytifyLayout.S4, vertical = PsytifyLayout.S2),
                    ) { onChoose(provider) }
                }
            }
        }
    }
}

/** One provider's tonal pill: its mark on the left of its name. */
@Composable
private fun ProviderButton(provider: SignInProvider, label: String, enabled: Boolean, modifier: Modifier, padding: PaddingValues, onClick: () -> Unit) {
    FilledTonalButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier,
        contentPadding = padding,
        colors = ButtonDefaults.filledTonalButtonColors(
            containerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            disabledContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            disabledContentColor = offColors(MaterialTheme.colorScheme).content,
        ),
    ) {
        Image(
            painterResource(provider.mark),
            contentDescription = null,
            modifier = Modifier.size(MARK),
            colorFilter = ColorFilter.tint(LocalContentColor.current),
        )
        Spacer(Modifier.width(MARK_GAP))
        Text(label, style = MaterialTheme.typography.labelMedium, textAlign = TextAlign.Center, color = LocalContentColor.current)
    }
}

/** The browser is open on the provider: the progress ring, what to do, «Annulla». */
@Composable
private fun Waiting(provider: SignInProvider, account: AccountSnapshot, onCancel: () -> Unit) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Badge { CircularProgressIndicator(Modifier.size(32.dp), strokeWidth = 3.dp) }
        Spacer(Modifier.height(16.dp))
        Text("Continua su ${provider.label}", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
        Spacer(Modifier.height(8.dp))
        Text(
            "Completa l'accesso nel browser, poi torna qui. Se l'hai chiuso, annulla e riprova.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(20.dp))
        OutlinedButton(onClick = onCancel, modifier = Modifier.fillMaxWidth().height(52.dp)) { Text("Annulla", style = MaterialTheme.typography.labelLarge) }
        account.error?.let { error ->
            Spacer(Modifier.height(12.dp))
            Text(error, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
        }
    }
}

/** The check of the confirmation: a disc, a ring and a tick that draw themselves once (a cut when still). */
@Composable
private fun CheckMark(side: Dp) {
    val still = LocalReduceMotion.current
    val progress = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(still) {
        if (still) progress.snapTo(1f) else progress.animateTo(1f, tween(560, easing = FastOutSlowInEasing))
    }
    val disc = MaterialTheme.colorScheme.primaryContainer
    val accent = MaterialTheme.colorScheme.primary
    Canvas(Modifier.size(side)) {
        val t = progress.value
        val ring = (t / 0.55f).coerceIn(0f, 1f)
        val tick = ((t - 0.55f) / 0.45f).coerceIn(0f, 1f)
        val stroke = size.minDimension / 14f
        drawCircle(disc.copy(alpha = ring))
        val inset = stroke / 2f
        drawArc(
            accent,
            startAngle = -90f,
            sweepAngle = 360f * ring,
            useCenter = false,
            topLeft = Offset(inset, inset),
            size = Size(size.width - stroke, size.height - stroke),
            style = Stroke(stroke, cap = StrokeCap.Round),
        )
        if (tick > 0f) {
            val path = Path().apply {
                moveTo(size.width * 0.30f, size.height * 0.52f)
                lineTo(size.width * 0.44f, size.height * 0.66f)
                lineTo(size.width * 0.71f, size.height * 0.37f)
            }
            val measure = PathMeasure().apply { setPath(path, false) }
            val part = Path()
            measure.getSegment(0f, measure.length * tick, part, true)
            drawPath(part, accent, style = Stroke(stroke * 1.15f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}
