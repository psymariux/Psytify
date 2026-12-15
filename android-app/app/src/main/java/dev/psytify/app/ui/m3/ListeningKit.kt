// The DJ and Wrapped on the phone (D-038, D-039, adapted): what the two full-screen listening surfaces share and
// the ways into them. The surfaces are Expressive (Constitution, section 2) and open over the shell as full-screen
// dialogs; the entries on the Home and the Profile are Balanced and Quiet: flat surfaces, no glow, no gradient.
// Colours are the theme's roles; the artwork's colour lives only inside the blurred cover under a flat scrim (D-017).
package dev.psytify.app.ui.m3

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.BlurredEdgeTreatment
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Covers
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.DjPhase
import dev.psytify.app.ui.icon.ArrowForwardIos
import dev.psytify.app.ui.icon.Lyrics
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.Trophy

/**
 * The ways into the two listening surfaces, given by the shell: open the DJ's stage, start the DJ and open its stage,
 * open the Wrapped story. The entries read it from [LocalListening], so a screen drawn without a shell has none.
 */
class ListeningLauncher(
    val openDj: () -> Unit,
    val startDj: () -> Unit,
    val openWrapped: () -> Unit,
)

val LocalListening = staticCompositionLocalOf<ListeningLauncher?> { null }

/** The two stages cover the whole window, edge to edge; back and the close button leave them. */
internal val StageProperties = DialogProperties(
    usePlatformDefaultWidth = false,
    decorFitsSystemWindows = false,
    dismissOnClickOutside = false,
)

/** How far the cover is blurred under a stage, in dp. */
private val StageBlur = 28.dp

/** How grey the cover is drawn under a stage (1 = its own colour). */
private const val StageSaturation = 0.35f

/** The cover's fade into the next one. */
private const val StageFadeMs = 420

/**
 * The cover of what is on stage, blurred and drawn grey under a flat scrim of the page colour at [scrim] (an
 * opacity), so the text over it keeps AA even over a white cover. No gradient, no glow (D-019). Without a cover, the
 * page colour alone.
 */
@Composable
internal fun CoverBackdrop(url: String?, scrim: Float, modifier: Modifier = Modifier.fillMaxSize()) {
    var small by remember(url) { mutableStateOf(url?.let { Covers.cached(it) }) }
    LaunchedEffect(url) {
        if (url != null && small == null) small = Covers.get(url)
    }
    val floor = MaterialTheme.colorScheme.background
    val grey = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(StageSaturation) }) }
    val still = LocalReduceMotion.current
    Box(modifier.background(floor)) {
        Crossfade(small, Modifier.fillMaxSize(), animationSpec = tween(if (still) 0 else StageFadeMs), label = "stageCover") { cover ->
            if (cover != null) {
                Image(
                    cover,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    colorFilter = grey,
                    modifier = Modifier.fillMaxSize().blur(StageBlur, BlurredEdgeTreatment.Rectangle),
                )
            }
        }
        Box(Modifier.fillMaxSize().background(floor.copy(alpha = scrim)))
    }
}

/**
 * The Home's two entries, near the top as on the streaming apps' phone Home: the DJ's card (a pill that starts it, or
 * a tap that opens its stage) and the «Wrapped» banner. One list item of the Home, nothing of its shelves.
 */
@Composable
fun HomeListeningEntries(modifier: Modifier = Modifier) {
    val launcher = LocalListening.current ?: return
    val dj by CoreHub.dj.collectAsStateWithLifecycle()
    val wrapped by CoreHub.wrapped.collectAsStateWithLifecycle()
    val colors = MaterialTheme.colorScheme
    val on = dj?.active == true
    val live = dj?.phase == DjPhase.SPEAKING
    val title = dj?.stage?.title
    Column(
        modifier.fillMaxWidth().padding(horizontal = PhoneGutter).padding(bottom = PsytifyLayout.S5),
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
    ) {
        // The DJ.
        Row(
            Modifier
                .fillMaxWidth()
                .clip(MoonShapes.Tile)
                .background(colors.surfaceContainerHigh)
                .clickable(role = Role.Button, onClickLabel = "Apri il DJ", onClick = launcher.openDj)
                .padding(PsytifyLayout.S4),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
        ) {
            Box(Modifier.size(48.dp).clip(CircleShape).background(colors.surfaceContainerHighest), contentAlignment = Alignment.Center) {
                Icon(SimpIcons.Lyrics, contentDescription = null, tint = if (live) colors.primary else colors.onSurface, modifier = Modifier.size(PsytifyLayout.ICON + 2.dp))
            }
            Column(Modifier.weight(1f)) {
                MonoMeta(if (on) dj?.kicker ?: "DJ" else "RADIO PERSONALE", color = if (live) colors.primary else colors.onSurfaceVariant)
                Text("DJ Psytify", style = PsytifyText.SECTION_TITLE, color = colors.onSurface, maxLines = 1)
                Text(
                    when {
                        !on -> "Sceglie i brani e li presenta a voce."
                        title != null -> "In onda · $title"
                        else -> "Sto preparando il set…"
                    },
                    style = PsytifyText.SECONDARY_BODY,
                    color = colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (on) {
                RoundIconButton(
                    SimpIcons.ArrowForwardIos,
                    "Apri il DJ",
                    launcher.openDj,
                    container = colors.surfaceContainerHighest,
                    iconSize = PsytifyLayout.ICON_SMALL,
                )
            } else {
                PillButton("Avvia", onClick = launcher.startDj, icon = SimpIcons.PlayArrow)
            }
        }
        // Wrapped.
        Row(
            Modifier
                .fillMaxWidth()
                .clip(MoonShapes.Tile)
                .background(colors.surfaceContainer)
                .clickable(role = Role.Button, onClickLabel = "Apri il Wrapped", onClick = launcher.openWrapped)
                .padding(horizontal = PsytifyLayout.S4, vertical = PsytifyLayout.S3)
                .semantics(mergeDescendants = true) {},
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
        ) {
            Icon(SimpIcons.Trophy, contentDescription = null, tint = colors.primary, modifier = Modifier.size(PsytifyLayout.ICON + 6.dp))
            Column(Modifier.weight(1f)) {
                MonoMeta("Wrapped ${wrapped?.year ?: 2026u}", color = colors.primary)
                Text("Il tuo anno in musica", style = PsytifyText.TRACK_TITLE, color = colors.onSurface, maxLines = 1)
            }
            Icon(SimpIcons.ArrowForwardIos, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON_SMALL))
        }
    }
}
