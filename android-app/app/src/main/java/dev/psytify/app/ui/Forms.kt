// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/home/SettingScreen.kt (the outlined text
// fields of its dialogs) and ui/screen/login/LoginScreen.kt (the centred logo over the form).
// Changes: the shared pieces of Psytify's own forms (sign-in, username, jam), the app's logo.
package dev.psytify.app.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.psytify.app.R

/** Psytify's logo: the launcher's mark on its round background. */
@Composable
fun PsytifyLogo(size: Dp = 72.dp, modifier: Modifier = Modifier) {
    Box(modifier.size(size).clip(CircleShape).background(colorResource(R.color.ic_launcher_background))) {
        Image(painterResource(R.mipmap.ic_launcher_foreground), contentDescription = "Psytify", modifier = Modifier.size(size))
    }
}

/** A one-line outlined field of a form; a masked one shows dots and never suggests or remembers. */
@Composable
fun FormLine(
    value: String,
    onValue: (String) -> Unit,
    label: String,
    ime: ImeAction = ImeAction.Done,
    capitals: Boolean = false,
    masked: Boolean = false,
    keyboard: KeyboardType = KeyboardType.Text,
    enabled: Boolean = true,
    onSubmit: (() -> Unit)? = null,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValue,
        singleLine = true,
        enabled = enabled,
        label = { Text(label, style = MaterialTheme.typography.bodySmall) },
        visualTransformation = if (masked) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            capitalization = if (capitals) KeyboardCapitalization.Characters else KeyboardCapitalization.None,
            autoCorrectEnabled = false,
            keyboardType = keyboard,
            imeAction = ime,
        ),
        keyboardActions = KeyboardActions(onAny = { onSubmit?.invoke() }),
        modifier = Modifier.fillMaxWidth(),
    )
}
