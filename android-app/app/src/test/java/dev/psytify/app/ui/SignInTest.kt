package dev.psytify.app.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import dev.psytify.app.design.PsytifyIdentity
import dev.psytify.app.rust.SignInMode
import dev.psytify.app.rust.SignInStep
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The sign-in form's pure parts: what is missing, and the colours that keep its texts readable. */
class SignInTest {
    private fun contrast(a: Color, b: Color): Double {
        val hi = maxOf(a.luminance(), b.luminance()).toDouble()
        val lo = minOf(a.luminance(), b.luminance()).toDouble()
        return (hi + 0.05) / (lo + 0.05)
    }

    private val scheme = PsytifyIdentity.SCHEME

    @Test
    fun theOffButtonKeepsItsLabelAtAA() {
        val off = offColors(scheme)
        assertTrue("off label ${contrast(off.container, off.content)}", contrast(off.container, off.content) >= 4.5)
    }

    @Test
    fun theOffButtonStillLooksOffBesideTheOnButton() {
        val off = offColors(scheme)
        // On: the accent's fill with its own label; off: a raised surface with the quiet text colour.
        assertTrue(off.container != scheme.primary)
        assertTrue(contrast(scheme.primary, scheme.surfaceContainer) > contrast(off.container, scheme.surfaceContainer))
        assertTrue(contrast(scheme.primary, scheme.onPrimary) >= 4.5)
    }

    @Test
    fun theTextsOfTheFormReadAtAAOnTheirGrounds() {
        // The line under the wordmark, on the page; the small texts, on the card; the error text, on its container.
        assertTrue(contrast(scheme.background, scheme.onSurfaceVariant) >= 4.5)
        assertTrue(contrast(scheme.surfaceContainer, scheme.onSurfaceVariant) >= 4.5)
        assertTrue(contrast(scheme.surfaceContainerHigh, scheme.onSurfaceVariant) >= 4.5)
        assertTrue(contrast(scheme.errorContainer, scheme.onErrorContainer) >= 4.5)
        assertTrue(contrast(scheme.surfaceContainer, scheme.error) >= 4.5)
    }

    @Test
    fun theHintNamesWhatIsMissingToSignIn() {
        val form = SignInStep.Form
        assertEquals("Scrivi l'email o il nome utente e la password.", missingHint(SignInMode.SIGN_IN, form, "", "", 0, 0))
        assertEquals("Scrivi la password.", missingHint(SignInMode.SIGN_IN, form, "ada", "", 0, 0))
        assertEquals("Scrivi l'email o il nome utente.", missingHint(SignInMode.SIGN_IN, form, "  ", "", 4, 0))
        assertNull(missingHint(SignInMode.SIGN_IN, form, "ada", "", 4, 0))
    }

    @Test
    fun theHintNamesWhatIsMissingToSignUpAndForTheCode() {
        val form = SignInStep.Form
        assertNotNull(missingHint(SignInMode.SIGN_UP, form, "", "ada", 8, 0))
        assertEquals("La password deve avere almeno 8 caratteri.", missingHint(SignInMode.SIGN_UP, form, "", "ada@example.org", 7, 0))
        assertNull(missingHint(SignInMode.SIGN_UP, form, "", "ada@example.org", 8, 0))
        val code = SignInStep.Code("a***@example.org")
        assertEquals("Scrivi le 6 cifre del codice.", missingHint(SignInMode.SIGN_IN, code, "", "", 0, 5))
        assertNull(missingHint(SignInMode.SIGN_IN, code, "", "", 0, 6))
    }
}
