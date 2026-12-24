// The DJ on the phone (D-038 adapted to a thumb): an Expressive stage, full screen, like the desktop's, with the
// blurred cover of the track on air under a flat scrim, one idle hero or the track and the DJ's words on air, the
// set as a row of covers, the vibes and voices as pills, and the controls at the bottom where the thumb is. The mark
// of the voice breathes only while the voice really plays (`DjPhase.SPEAKING`, the core polls the audio output); it
// is state-driven, not a level meter, and it stays still with reduced motion. All the words come from the core
// (`DjSnapshot`): the stage words nothing of its own but the hero.
package dev.psytify.app.ui.m3

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import dev.psytify.app.R
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyM3Motion
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.DjAction
import dev.psytify.app.rust.DjPhase
import dev.psytify.app.rust.DjSnapshot
import dev.psytify.app.rust.DjVibe
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.TrackItem
import dev.psytify.app.ui.icon.Bolt
import dev.psytify.app.ui.icon.CenterFocus
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.Error
import dev.psytify.app.ui.icon.Explore
import dev.psytify.app.ui.icon.History
import dev.psytify.app.ui.icon.Insights
import dev.psytify.app.ui.icon.Lyrics
import dev.psytify.app.ui.icon.Moon
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.PlaylistAdd
import dev.psytify.app.ui.icon.Send
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.SkipNext
import dev.psytify.app.ui.icon.Stop
import dev.psytify.app.ui.icon.VolumeOff
import dev.psytify.app.ui.icon.VolumeUp

/**
 * The page colour over the cover, as an opacity: AA for `onSurface` (about 7:1) and for the lifted secondary text
 * over a white cover (D-038 measured 0.78 on the desktop).
 */
private const val DjScrim = 0.78f

/** How far the secondary text is lifted towards the primary one over the cover (the grey alone is about 3.6:1 there). */
private const val MutedLift = 0.4f

/** The voice mark's breath: opacity between these, one way in this many ms (a cycle is twice that: 1.4 s). */
private const val BreathLow = 0.55f
private const val BreathHalfMs = 700

/** The side of a cover in the set row. */
private val SetCover = 96.dp

/** The widest the track's cover gets on the stage. */
private val StageCover = 280.dp

/** The DJ's stage in its own full-screen window; [onClose] is the close button and the system's back. */
@Composable
fun DjStageDialog(dj: DjSnapshot?, core: PsytifyCore, onClose: () -> Unit) {
    Dialog(onDismissRequest = onClose, properties = StageProperties) {
        ForceDarkContent { DjStage(dj, core, onClose) }
    }
}

/** The stage without its window, so a test can draw it. */
@Composable
internal fun DjStage(dj: DjSnapshot?, core: PsytifyCore, onClose: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val on = dj?.active == true
    Box(Modifier.fillMaxSize().background(colors.background).semantics { paneTitle = "DJ" }) {
        CoverBackdrop(dj?.backdropCoverUrl, DjScrim)
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
            DjTopRow(dj, onClose)
            Column(
                Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = PhoneGutter),
                verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S5),
            ) {
                if (dj != null && on) DjOnAir(dj, core) else DjHero(dj)
                DjRequest(dj, core)
                Spacer(Modifier.height(PsytifyLayout.S2))
            }
            DjDock(dj, core)
        }
        Notices(Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = PsytifyLayout.S7 + PsytifyLayout.S2))
    }
}

/** The secondary text over the cover: `onSurfaceVariant` lifted [MutedLift] towards `onSurface`. */
@Composable
private fun muted(): Color = lerp(MaterialTheme.colorScheme.onSurfaceVariant, MaterialTheme.colorScheme.onSurface, MutedLift)

/** Close on the left, what the DJ is doing in mono next to it. */
@Composable
private fun DjTopRow(dj: DjSnapshot?, onClose: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = PsytifyLayout.S3).padding(top = PsytifyLayout.S2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        RoundIconButton(
            SimpIcons.Close,
            "Chiudi il DJ",
            onClose,
            container = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f),
        )
        if (dj?.active == true) {
            Image(
                painterResource(R.drawable.psytify_dj_icon),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.size(24.dp).clip(MoonShapes.Soft),
            )
        }
        MonoMeta(dj?.kicker ?: "DJ IN PAUSA", color = muted(), modifier = Modifier.weight(1f))
    }
}

/** The idle stage: a large «DJ», what it does and what a start will use. Never «nessun brano». */
@Composable
private fun DjHero(dj: DjSnapshot?) {
    Column(Modifier.padding(top = PsytifyLayout.S7), verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
        ) {
            Image(
                painterResource(R.drawable.psytify_dj_icon),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.size(88.dp).clip(MoonShapes.Hero),
            )
            Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
                MonoMeta("PSYTIFY · RADIO PERSONALE", color = muted())
                // One size above DISPLAY for this hero only (D-038), not a new role.
                Text(
                    "DJ",
                    style = PsytifyText.DISPLAY.copy(fontSize = 88.sp, lineHeight = 88.sp, letterSpacing = (-1.5).sp),
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
        Text(
            "Sceglie i brani al posto tuo e li presenta a voce, tra una canzone e l'altra: un set alla volta, sul tuo gusto.",
            style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Normal),
            color = muted(),
        )
        dj?.error?.let { DjError(it) }
    }
}

/** On air: the track, the DJ's words, the set and its save. */
@Composable
private fun DjOnAir(dj: DjSnapshot, core: PsytifyCore) {
    val colors = MaterialTheme.colorScheme
    val stage = dj.stage
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S5)) {
        Artwork(
            stage?.coverUrl,
            Modifier.fillMaxWidth().widthIn(max = StageCover).aspectRatio(1f),
            shape = MoonShapes.Hero,
            large = true,
            contentDescription = stage?.title,
        )
        Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
            MonoMeta(dj.stageLabel, color = colors.primary)
            Text(
                stage?.title ?: "Il tuo DJ",
                style = PsytifyText.PAGE_TITLE,
                color = colors.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                stage?.artist ?: "Sto scegliendo i brani",
                style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Medium),
                color = muted(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        DjVoiceBlock(dj)
        dj.error?.let { DjError(it) }
        if (dj.tracks.isNotEmpty()) DjSet(dj, core)
    }
}

/** The requests offered as pills, the same as the desktop's. */
private val Suggestions = listOf("Rock anni 80", "Jazz per la sera", "Qualcosa per studiare", "Rap italiano per allenarmi")

/** «Chiedi al DJ»: a genre, an artist, a mood in one's own words, some examples, and what became of the request. */
@Composable
private fun DjRequest(dj: DjSnapshot?, core: PsytifyCore) {
    val focus = LocalFocusManager.current
    var text by remember { mutableStateOf("") }
    val asking = dj?.asking == true
    val ask = { request: String ->
        if (request.isNotBlank() && !asking) {
            core.dj(DjAction.Ask(request.trim()))
            text = ""
            focus.clearFocus()
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S3)) {
        Text("Chiedi al DJ", style = PsytifyText.SECTION_TITLE, color = MaterialTheme.colorScheme.onSurface)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            OutlinedTextField(
                value = text,
                onValueChange = { text = it },
                singleLine = true,
                shape = MoonShapes.Pill,
                placeholder = { Text("Un genere, un artista, un umore…", style = PsytifyText.SECONDARY_BODY, color = muted(), maxLines = 1) },
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(onSend = { ask(text) }),
                modifier = Modifier.weight(1f),
            )
            RoundIconButton(SimpIcons.Send, "Chiedi", { ask(text) })
        }
        LazyRow(horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            itemsIndexed(Suggestions, key = { _, suggestion -> suggestion }) { _, suggestion ->
                PickPill(label = suggestion, icon = null, selected = false, height = PsytifyLayout.CONTROL, onClick = { ask(suggestion) })
            }
        }
        dj?.askLine?.let { Text(it, style = PsytifyText.SECONDARY_BODY, color = muted()) }
    }
}

/** The mark of the voice, who speaks, and the words: live subtitles, a skeleton while it prepares, or the last line. */
@Composable
private fun DjVoiceBlock(dj: DjSnapshot) {
    val colors = MaterialTheme.colorScheme
    val speaking = dj.phase == DjPhase.SPEAKING
    val breath = voiceBreath(speaking)
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S3)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            Icon(
                SimpIcons.Lyrics,
                contentDescription = null,
                tint = if (speaking) colors.primary else muted(),
                modifier = Modifier.size(PsytifyLayout.ICON + 2.dp).graphicsLayer { alpha = breath.value },
            )
            MonoMeta(dj.speaker, color = muted())
        }
        when (dj.phase) {
            DjPhase.SPEAKING -> Text(
                dj.caption.orEmpty(),
                style = PsytifyText.PAGE_TITLE.copy(fontSize = 24.sp, lineHeight = 32.sp, fontWeight = FontWeight.Medium),
                color = colors.onSurface,
            )
            DjPhase.PREPARING -> Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                CircularProgressIndicator(Modifier.size(PsytifyLayout.ICON), strokeWidth = 2.dp, color = muted())
                // Still bars, not a shimmer: the wait is the core's, there is nothing to sweep.
                listOf(1f, 0.82f, 0.56f).forEach { share ->
                    Box(
                        Modifier
                            .fillMaxWidth(share)
                            .height(PsytifyLayout.S3)
                            .clip(MoonShapes.Pill)
                            .background(colors.onSurface.copy(alpha = 0.12f)),
                    )
                }
            }
            else -> dj.caption?.let { line ->
                Text(line, style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Normal), color = muted(), maxLines = 5, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The opacity of the voice mark: it breathes between [BreathLow] and 1 while [active] (the voice really plays) and is
 * 1, still, otherwise; under reduced motion it never moves.
 */
@Composable
private fun voiceBreath(active: Boolean): State<Float> {
    if (!active || LocalReduceMotion.current) return rememberUpdatedState(1f)
    return rememberInfiniteTransition(label = "voice").animateFloat(
        initialValue = 1f,
        targetValue = BreathLow,
        animationSpec = infiniteRepeatable(tween(BreathHalfMs, easing = PsytifyM3Motion.FAST_OUT_SLOW_IN), RepeatMode.Reverse),
        label = "breath",
    )
}

/** One quiet line with the error icon, never a red block; the music is not stopped by it. */
@Composable
private fun DjError(text: String) {
    Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
        Icon(SimpIcons.Error, contentDescription = null, tint = muted(), modifier = Modifier.size(PsytifyLayout.ICON_SMALL).padding(top = 2.dp))
        Text(text, style = PsytifyText.SECONDARY_BODY, color = muted())
    }
}

/** «Prossimi nel set»: the covers (played dimmed, the one on air ringed), a tap plays from there, and the save. */
@Composable
private fun DjSet(dj: DjSnapshot, core: PsytifyCore) {
    val colors = MaterialTheme.colorScheme
    val current = dj.currentIndex?.toInt()
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S3)) {
        Column {
            Text("Prossimi nel set", style = PsytifyText.SECTION_TITLE, color = colors.onSurface)
            MonoMeta("${dj.setLine} · VIBE ${dj.effectiveVibeLabel}", color = muted())
        }
        LazyRow(
            // The row runs to the screen's edge: the gutter is its padding, not the column's.
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
            contentPadding = PaddingValues(end = PhoneGutter),
        ) {
            itemsIndexed(dj.tracks, key = { index, track -> "$index:${track.id}" }) { index, track ->
                SetTile(track, index, current, onClick = { core.djPlay(index.toUInt()) })
            }
        }
        PillButton("Salva come playlist", onClick = core::djSaveSet, icon = SimpIcons.PlaylistAdd, filled = false)
    }
}

@Composable
private fun SetTile(track: TrackItem, index: Int, current: Int?, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val onAir = current == index
    val played = current != null && index < current
    val state = when {
        onAir -> "in onda"
        played -> "già suonato"
        else -> "a seguire"
    }
    Column(
        Modifier
            .width(SetCover + PsytifyLayout.S2)
            .clip(MoonShapes.Soft)
            .clickable(role = Role.Button, onClickLabel = "Riproduci da qui", onClick = onClick)
            .padding(PsytifyLayout.S1)
            .semantics(mergeDescendants = true) {
                contentDescription = "${track.title}, ${track.artist}"
                stateDescription = state
            },
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1),
    ) {
        Artwork(
            track.coverUrl,
            Modifier
                .size(SetCover)
                .graphicsLayer { alpha = if (played) 0.45f else 1f }
                .then(if (onAir) Modifier.border(2.dp, colors.primary, MoonShapes.Soft) else Modifier),
            shape = MoonShapes.Soft,
        )
        // The mark of the one on air is a word, not only the ring (nothing by colour alone).
        MonoMeta(if (onAir) "ORA" else "%02d".format(index + 1), color = if (onAir) colors.primary else muted())
        Text(track.title, style = PsytifyText.SECONDARY_BODY, color = colors.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** The bottom of the stage, under the thumb: the vibes, the voices, then Start or the three controls. */
@Composable
private fun DjDock(dj: DjSnapshot?, core: PsytifyCore) {
    val colors = MaterialTheme.colorScheme
    val vibes = remember(core) { core.djVibes() }
    val voices = remember(core) { core.djVoices() }
    Column(
        Modifier
            .fillMaxWidth()
            .background(colors.background.copy(alpha = 0.86f))
            .padding(top = PsytifyLayout.S3, bottom = PsytifyLayout.S3),
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
    ) {
        LazyRow(
            contentPadding = PaddingValues(horizontal = PhoneGutter),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
        ) {
            itemsIndexed(vibes, key = { _, option -> option.vibe.name }) { _, option ->
                PickPill(
                    label = option.label,
                    icon = vibeIcon(option.vibe),
                    selected = dj?.vibe == option.vibe,
                    height = PsytifyLayout.CONTROL_LARGE,
                    onClick = { core.dj(DjAction.SwitchVibe(option.vibe)) },
                )
            }
        }
        LazyRow(
            contentPadding = PaddingValues(horizontal = PhoneGutter),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            item(key = "voice-label") {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
                    Icon(SimpIcons.Lyrics, contentDescription = null, tint = muted(), modifier = Modifier.size(PsytifyLayout.ICON_SMALL))
                    MonoMeta("Voce", color = muted())
                    Spacer(Modifier.width(PsytifyLayout.S1))
                }
            }
            itemsIndexed(voices, key = { _, option -> option.voice.name }) { _, option ->
                PickPill(
                    label = option.label,
                    icon = null,
                    selected = dj?.voice == option.voice,
                    height = PsytifyLayout.CONTROL,
                    onClick = { core.dj(DjAction.SetVoice(option.voice)) },
                )
            }
        }
        Spacer(Modifier.height(PsytifyLayout.S1))
        if (dj?.active == true) {
            DjControls(dj, core)
        } else {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                PillButton("Avvia il DJ", onClick = { core.dj(DjAction.Start) }, icon = SimpIcons.PlayArrow)
                MonoMeta(dj?.idleSummary ?: "VIBE AUTO · VOCE DIEGO", color = muted())
            }
        }
    }
}

/** Stop (filled), «Cambia set» and the voice's mute, each with its mono caption; 64 and 48 dp round, on the thumb's reach. */
@Composable
private fun DjControls(dj: DjSnapshot, core: PsytifyCore) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth().padding(horizontal = PhoneGutter), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.Top) {
        DockButton("Stop") {
            RoundIconButton(
                SimpIcons.Stop,
                "Ferma il DJ",
                { core.dj(DjAction.Stop) },
                size = 64.dp,
                tint = colors.background,
                container = colors.onSurface,
                iconSize = PsytifyLayout.ICON + 4.dp,
            )
        }
        DockButton("Cambia set") {
            RoundIconButton(SimpIcons.SkipNext, "Cambia set", { core.dj(DjAction.NextSet) }, size = 64.dp, iconSize = PsytifyLayout.ICON + 4.dp)
        }
        DockButton(if (dj.muted) "Voce off" else "Voce on") {
            RoundIconButton(
                if (dj.muted) SimpIcons.VolumeOff else SimpIcons.VolumeUp,
                if (dj.muted) "Riattiva la voce del DJ" else "Disattiva la voce del DJ",
                { core.dj(DjAction.ToggleMute) },
                size = 64.dp,
                iconSize = PsytifyLayout.ICON + 4.dp,
                state = if (dj.muted) "disattivata" else "attiva",
            )
        }
    }
}

/** A round control with its mono caption under it; the button already names itself, so the caption is for the eye only. */
@Composable
private fun DockButton(caption: String, button: @Composable () -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
        button()
        MonoMeta(caption, color = muted(), modifier = Modifier.clearAndSetSemantics {})
    }
}

/**
 * One pill for both pickers (D-038): selected = the raised surface, medium weight, the accent on the icon and a
 * hairline of it; at rest a faint wash. [height] is 44 dp for the vibes and 36 dp for the quieter voices; both reach
 * 48 dp to touch.
 */
@Composable
private fun PickPill(label: String, icon: ImageVector?, selected: Boolean, height: Dp, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier
            .minimumInteractiveComponentSize()
            .height(height)
            .clip(MoonShapes.Pill)
            .background(if (selected) colors.surfaceContainerHighest else colors.onSurface.copy(alpha = 0.06f))
            .then(if (selected) Modifier.border(1.dp, colors.primary.copy(alpha = 0.7f), MoonShapes.Pill) else Modifier)
            .clickable(role = Role.Tab, onClick = onClick)
            .semantics { this.selected = selected }
            .padding(horizontal = PsytifyLayout.S4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = if (selected) colors.primary else colors.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON))
        }
        Text(
            label,
            style = PsytifyText.SECONDARY_BODY.copy(fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal),
            color = if (selected) colors.onSurface else colors.onSurfaceVariant,
            maxLines = 1,
        )
    }
}

/** The glyph of a vibe: Auto `sparkles`, Energia `zap`, Notturno `moon`, Classici `history`, Scoperta `compass`, Focus `focus`. */
internal fun vibeIcon(vibe: DjVibe): ImageVector = when (vibe) {
    DjVibe.AUTO -> SimpIcons.Insights
    DjVibe.ENERGIA -> SimpIcons.Bolt
    DjVibe.NOTTURNO -> SimpIcons.Moon
    DjVibe.CLASSICI -> SimpIcons.History
    DjVibe.SCOPERTA -> SimpIcons.Explore
    DjVibe.FOCUS -> SimpIcons.CenterFocus
}
