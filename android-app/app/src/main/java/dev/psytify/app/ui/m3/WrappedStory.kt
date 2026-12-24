// Psytify Wrapped on the phone (D-039 adapted to a thumb): the year as a full-screen story of the same nine slides as
// the desktop's, in the shape of the streaming services' yearly stories (the owner asked for that structure for this one
// surface, so under rule 12 of the design skill it wins over the anti-pattern list): segmented progress bars at the top
// that fill over 8 s and move on by themselves, a tap on the right or left half goes forward or back, holding pauses,
// and an X closes it. Everything inside stays Psytify: flat page and surface tokens, Geist Sans statements, Geist Mono
// numbers, the accent on one idea per slide, Phosphor icons only, no gradient and no glow. The artist and song slides lie
// on the blurred cover of their subject under a flat scrim; no other slide takes artwork colour. With reduced motion
// nothing moves on its own: no auto-advance, no entrance, no count-up. The numbers come worded from the core
// (`WrappedSnapshot`): the story counts up to them, it computes none.
package dev.psytify.app.ui.m3

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.design.PsytifyTiming
import dev.psytify.app.rust.AuraKind
import dev.psytify.app.rust.DayPeriod
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.WrappedSlide
import dev.psytify.app.rust.WrappedSnapshot
import dev.psytify.app.ui.icon.Album
import dev.psytify.app.ui.icon.Clock
import dev.psytify.app.ui.icon.Close
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.GraphicEq
import dev.psytify.app.ui.icon.Groups
import dev.psytify.app.ui.icon.Headphones
import dev.psytify.app.ui.icon.Lyrics
import dev.psytify.app.ui.icon.MusicNote
import dev.psytify.app.ui.icon.Moon
import dev.psytify.app.ui.icon.Pause
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.PlaylistAdd
import dev.psytify.app.ui.icon.QueueMusic
import dev.psytify.app.ui.icon.RestartAlt
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.Speaker
import dev.psytify.app.ui.icon.Sun
import dev.psytify.app.ui.icon.Sunrise
import dev.psytify.app.ui.icon.Sunset
import dev.psytify.app.ui.icon.Trophy
import java.text.NumberFormat
import java.util.Locale
import kotlinx.coroutines.launch

/** Each slide's time before the next, as on the desktop. */
private const val SlideMs = 8000

/** The artist and song slides' scrim over their cover: the page colour at this opacity. */
private const val CoverScrim = 0.74f

/** What the chrome (bars, pause, close) takes from the top of a slide, under the status bar. */
private val ChromeHeight = 84.dp

/** How many of the top artists and songs a slide lists. */
private const val Listed = 5

/** The story in its own full-screen window; [onClose] is the X and the system's back. */
@Composable
fun WrappedStoryDialog(wrapped: WrappedSnapshot?, core: PsytifyCore, onClose: () -> Unit) {
    // The year refreshes from the server as the story opens; its soundtrack is the top song, but only when nothing
    // else is playing: a phone does not replace what the person listens to without being asked.
    val playback by CoreHub.playback.collectAsStateWithLifecycle()
    val playing = playback?.snapshot?.state is PlayerState.Playing
    val nowId = playback?.snapshot?.track?.id
    var soundtrack by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) { core.wrappedOpen() }
    LaunchedEffect(wrapped?.canSave) {
        if (!soundtrack && wrapped?.canSave == true) {
            soundtrack = true
            if (!playing) core.wrappedPlay(0u)
        }
    }
    Dialog(onDismissRequest = onClose, properties = StageProperties) {
        ForceDarkContent { WrappedStory(wrapped, core, nowId, onClose) }
    }
}

/** The story without its window, so a test can draw it. */
@Composable
internal fun WrappedStory(wrapped: WrappedSnapshot?, core: PsytifyCore, nowId: String?, onClose: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val still = LocalReduceMotion.current
    val slides = wrapped?.slides ?: emptyList()
    val last = (slides.size - 1).coerceAtLeast(0)
    var index by rememberSaveable { mutableStateOf(0) }
    val at = index.coerceIn(0, last)
    var holding by remember { mutableStateOf(false) }
    var stopped by rememberSaveable { mutableStateOf(false) }
    val paused = holding || stopped || still || slides.isEmpty()
    // The current slide's fill: a new one for each slide, so a slide starts at zero; it keeps its value while paused.
    val progress = remember(at) { Animatable(0f) }
    LaunchedEffect(at, paused, last) {
        if (paused) return@LaunchedEffect
        val remaining = ((1f - progress.value) * SlideMs).toInt()
        progress.animateTo(1f, tween(remaining, easing = LinearEasing))
        if (at < last) index = at + 1
    }
    val scope = rememberCoroutineScope()
    val forward = { if (at < last) index = at + 1 }
    val back = { if (at > 0) index = at - 1 }
    val restart = {
        index = 0
        stopped = false
        scope.launch { progress.snapTo(0f) }
        Unit
    }
    val goForward by rememberUpdatedState(forward)
    val goBack by rememberUpdatedState(back)

    Box(
        Modifier
            .fillMaxSize()
            .background(colors.background)
            .semantics {
                paneTitle = "Wrapped"
                customActions = listOf(
                    CustomAccessibilityAction("Slide successiva") { goForward(); true },
                    CustomAccessibilityAction("Slide precedente") { goBack(); true },
                )
            }
            .pointerInput(Unit) {
                detectTapGestures(
                    // Holding pauses while the finger is down; letting go goes on. A hold is not a tap.
                    onLongPress = { holding = true },
                    onPress = {
                        tryAwaitRelease()
                        holding = false
                    },
                    onTap = { offset -> if (offset.x < size.width / 2f) goBack() else goForward() },
                )
            },
    ) {
        if (wrapped != null && slides.isNotEmpty()) {
            Crossfade(at, Modifier.fillMaxSize(), animationSpec = tween(if (still) 0 else PsytifyTiming.COMPONENT_MS), label = "slide") { shown ->
                SlideLayer(slides.getOrElse(shown) { WrappedSlide.EMPTY }, wrapped, core, nowId, forward, restart)
            }
        }
        StoryChrome(
            count = slides.size,
            at = at,
            fill = { if (still) 1f else progress.value },
            year = wrapped?.year?.toInt(),
            stopped = stopped || still,
            canPause = !still,
            onPause = { stopped = !stopped },
            onClose = onClose,
        )
        Notices(Modifier.align(Alignment.BottomCenter).navigationBarsPadding())
    }
}

/** The bars and the two buttons over every slide, on the top of the screen. */
@Composable
private fun StoryChrome(
    count: Int,
    at: Int,
    fill: () -> Float,
    year: Int?,
    stopped: Boolean,
    canPause: Boolean,
    onPause: () -> Unit,
    onClose: () -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = PsytifyLayout.S3).padding(top = PsytifyLayout.S2),
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1),
    ) {
        Row(
            Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = "Slide ${at + 1} di $count" },
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S1),
        ) {
            repeat(count) { slide ->
                SegmentBar(
                    fill = { if (slide < at) 1f else if (slide == at) fill() else 0f },
                    modifier = Modifier.weight(1f),
                )
            }
        }
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            MonoMeta("Wrapped ${year ?: ""}".trim(), color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.weight(1f).padding(start = PsytifyLayout.S1))
            if (canPause) {
                RoundIconButton(
                    if (stopped) SimpIcons.PlayArrow else SimpIcons.Pause,
                    if (stopped) "Riprendi la storia" else "Metti in pausa la storia",
                    onPause,
                    container = Color.Transparent,
                )
            }
            RoundIconButton(SimpIcons.Close, "Chiudi il Wrapped", onClose, container = Color.Transparent)
        }
    }
}

/** One segment of the progress: a rounded 3 dp line, filled to [fill] (read while drawing). */
@Composable
private fun SegmentBar(fill: () -> Float, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    val track = colors.onSurface.copy(alpha = 0.24f)
    val done = colors.onSurface
    Canvas(modifier.height(3.dp)) {
        val round = CornerRadius(size.height / 2f)
        drawRoundRect(track, cornerRadius = round)
        val width = size.width * fill().coerceIn(0f, 1f)
        if (width > 0f) drawRoundRect(done, size = Size(width, size.height), cornerRadius = round)
    }
}

/** A slide, on its backdrop (the artist and song slides lie on their cover), entering as the identity's artwork timing says. */
@Composable
private fun SlideLayer(
    slide: WrappedSlide,
    wrapped: WrappedSnapshot,
    core: PsytifyCore,
    nowId: String?,
    onNext: () -> Unit,
    onRestart: () -> Unit,
) {
    val still = LocalReduceMotion.current
    val enter = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) {
        if (enter.value < 1f) enter.animateTo(1f, tween(PsytifyTiming.ARTWORK_MS, easing = PsytifyTiming.FAST_OUT_SLOW_IN))
    }
    val artistCover = wrapped.topArtists.firstOrNull()?.coverUrl ?: wrapped.topTracks.firstOrNull()?.track?.coverUrl
    val songCover = wrapped.topTracks.firstOrNull()?.track?.coverUrl
    Box(Modifier.fillMaxSize()) {
        when (slide) {
            WrappedSlide.ARTIST, WrappedSlide.ARTISTS -> CoverBackdrop(artistCover, CoverScrim)
            WrappedSlide.SONG, WrappedSlide.SONGS -> CoverBackdrop(songCover, CoverScrim)
            else -> {}
        }
        Box(
            Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(top = ChromeHeight, bottom = PsytifyLayout.S4)
                .padding(horizontal = PhoneGutter)
                .graphicsLayer {
                    alpha = enter.value
                    translationY = (1f - enter.value) * PsytifyTiming.ENTER_RISE.toPx()
                },
            contentAlignment = Alignment.CenterStart,
        ) {
            val t = enter.asState()
            when (slide) {
                WrappedSlide.INTRO -> IntroSlide(wrapped, onNext)
                WrappedSlide.MINUTES -> MinutesSlide(wrapped, t)
                WrappedSlide.MOMENT -> MomentSlide(wrapped, t)
                WrappedSlide.ARTIST -> ArtistSlide(wrapped, t)
                WrappedSlide.ARTISTS -> ArtistsSlide(wrapped)
                WrappedSlide.SONG -> SongSlide(wrapped, t, nowId)
                WrappedSlide.SONGS -> SongsSlide(wrapped, core, nowId)
                WrappedSlide.AURA -> AuraSlide(wrapped, t)
                WrappedSlide.SUMMARY -> SummarySlide(wrapped, core, onRestart)
                WrappedSlide.EMPTY -> EmptySlide()
            }
        }
    }
}

// The pieces the slides are made of.

/** A Geist statement at [size] sp. */
@Composable
private fun Statement(text: String, size: Int, modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.onSurface, maxLines: Int = 4) {
    Text(
        text,
        style = PsytifyText.DISPLAY.copy(fontSize = size.sp, lineHeight = (size * 1.1f).sp),
        color = color,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

/** A line of body text between the statements. */
@Composable
private fun Line(text: String, modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines: Int = 4) {
    Text(
        text,
        style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Normal),
        color = color,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

/** A Geist Mono number at [size] sp. */
@Composable
private fun Figure(text: String, size: Int, modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.onSurface) {
    Text(
        text,
        style = PsytifyText.NUMERIC.copy(fontSize = size.sp, lineHeight = (size * 1.15f).sp),
        color = color,
        maxLines = 1,
        softWrap = false,
        modifier = modifier,
    )
}

/** The slide's icon and its numbered mono kicker, «01 · IL TUO TEMPO». */
@Composable
private fun Kicker(icon: ImageVector, text: String) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(PsytifyLayout.ICON))
        MonoMeta(text, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** `1234567` as «1.234.567». */
private fun grouped(value: Long): String = NumberFormat.getIntegerInstance(Locale.ITALY).format(value)

/** [target] counted up to by the entrance [t] (0 to 1); at the end, the core's own text. */
private fun counted(target: Long, final: String, t: Float): String =
    if (t >= 1f) final else grouped((target * t.coerceIn(0f, 1f)).toLong())

private fun periodIcon(period: DayPeriod): ImageVector = when (period) {
    DayPeriod.MORNING -> SimpIcons.Sunrise
    DayPeriod.AFTERNOON -> SimpIcons.Sun
    DayPeriod.EVENING -> SimpIcons.Sunset
    DayPeriod.NIGHT -> SimpIcons.Moon
}

private fun auraIcon(aura: AuraKind): ImageVector = when (aura) {
    AuraKind.AUDIOFILO_PURO -> SimpIcons.Headphones
    AuraKind.NOTTAMBULO -> SimpIcons.Moon
    AuraKind.MATTINIERO -> SimpIcons.Sunrise
    AuraKind.ESPLORATORE_SONORO -> SimpIcons.Album
    AuraKind.FAN_DEVOTO -> SimpIcons.FavoriteBorder
    AuraKind.RITMO_QUOTIDIANO -> SimpIcons.GraphicEq
}

// The nine slides.

/** 1. «Il tuo 2026 in musica». */
@Composable
private fun IntroSlide(wrapped: WrappedSnapshot, onNext: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S5)) {
        Column {
            Statement("Il tuo ${wrapped.year}", 56)
            Statement("in musica", 56)
        }
        Line("Un anno di ascolti, raccontato in poche schermate.")
        PillButton("Inizia", onClick = onNext, icon = SimpIcons.PlayArrow)
    }
}

/** 2. The minutes listened, and what they come to. */
@Composable
private fun MinutesSlide(wrapped: WrappedSnapshot, t: State<Float>) {
    val colors = MaterialTheme.colorScheme
    val minutes = counted(wrapped.totalMinutes.toLong(), wrapped.minutesText, t.value)
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Kicker(SimpIcons.Clock, "01 · IL TUO TEMPO")
        Line("Quest'anno hai ascoltato")
        Column {
            Figure(minutes, if (wrapped.minutesText.length > 7) 48 else 64)
            Statement("minuti", 32)
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            Icon(SimpIcons.Headphones, contentDescription = null, tint = colors.primary, modifier = Modifier.size(PsytifyLayout.ICON + 2.dp))
            Statement("= ${wrapped.spanText} di musica", 22, color = colors.primary, maxLines = 2)
        }
        Spacer(Modifier.height(PsytifyLayout.S2))
        Box(Modifier.fillMaxWidth().height(1.dp).background(colors.outlineVariant))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
            Stat(counted(wrapped.totalPlays.toLong(), wrapped.playsText, t.value), "Ascolti", Modifier.weight(1f))
            Stat(counted(wrapped.uniqueTracks.toLong(), wrapped.uniqueTracksText, t.value), "Brani diversi", Modifier.weight(1f))
            Stat(counted(wrapped.uniqueArtists.toLong(), wrapped.uniqueArtistsText, t.value), "Artisti", Modifier.weight(1f))
        }
    }
}

@Composable
private fun Stat(value: String, label: String, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
        Figure(value, 22)
        MonoMeta(label, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 2)
    }
}

/** 3. The part of the day that is yours, with the four parts as bars (the peak one in the accent). */
@Composable
private fun MomentSlide(wrapped: WrappedSnapshot, t: State<Float>) {
    val colors = MaterialTheme.colorScheme
    val peak = wrapped.peakPeriod
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Kicker(if (peak != null) periodIcon(peak) else SimpIcons.Clock, "02 · IL TUO MOMENTO")
        Line("Ascolti di più")
        Statement(wrapped.peakPhrase, 48, color = colors.primary)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            Icon(SimpIcons.Clock, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON_SMALL))
            Figure("Il picco alle ${wrapped.peakHourText}", 14)
        }
        Spacer(Modifier.height(PsytifyLayout.S2))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2), verticalAlignment = Alignment.Bottom) {
            wrapped.parts.forEach { part ->
                val fraction = (part.heightPercent.toFloat() / 100f * t.value).coerceIn(0f, 1f)
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
                    Figure("${part.sharePercent}%", 13, color = if (part.peak) colors.onSurface else colors.onSurfaceVariant)
                    // The bars are the data: plain rectangles, the peak one in the accent.
                    Box(Modifier.fillMaxWidth().height(140.dp), contentAlignment = Alignment.BottomCenter) {
                        Box(
                            Modifier
                                .fillMaxWidth()
                                .fillMaxHeight(fraction)
                                .clip(RoundedCornerShape(topStart = 4.dp, topEnd = 4.dp))
                                .background(if (part.peak) colors.primary else colors.surfaceContainerHighest),
                        )
                    }
                    Icon(periodIcon(part.period), contentDescription = null, tint = if (part.peak) colors.primary else colors.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON))
                    Text(part.label, style = PsytifyText.SECONDARY_BODY, color = if (part.peak) colors.onSurface else colors.onSurfaceVariant, maxLines = 1)
                    MonoMeta(part.hours, color = colors.onSurfaceVariant)
                }
            }
        }
    }
}

/** 4. The top artist. */
@Composable
private fun ArtistSlide(wrapped: WrappedSnapshot, t: State<Float>) {
    val colors = MaterialTheme.colorScheme
    val artist = wrapped.topArtists.firstOrNull() ?: return
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Artwork(artist.coverUrl, Modifier.size(192.dp), shape = CircleShape, large = true, contentDescription = artist.name)
        Kicker(SimpIcons.Trophy, "03 · ARTISTA N.1")
        Line("Il tuo artista n.1")
        Statement(artist.name, if (artist.name.length > 16) 36 else 48, maxLines = 3)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            Figure(counted(artist.plays.toLong(), artist.playsText, t.value), 32, color = colors.primary)
            Text("ascolti · ${artist.sharePercent}% del tuo anno", style = PsytifyText.SECONDARY_BODY, color = colors.onSurfaceVariant, modifier = Modifier.padding(bottom = 4.dp))
        }
        artist.topTrack?.let { Line("Il brano che hai amato di più: $it", maxLines = 3) }
    }
}

/** 5. The five artists. */
@Composable
private fun ArtistsSlide(wrapped: WrappedSnapshot) {
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Kicker(SimpIcons.Lyrics, "04 · I TUOI ARTISTI")
        Statement("I tuoi artisti più ascoltati", 32)
        RankHeader("Artista")
        wrapped.topArtists.take(Listed).forEachIndexed { index, artist ->
            RankRow(
                rank = index + 1,
                title = artist.name,
                subtitle = null,
                right = artist.playsText,
                accent = index == 0,
                onClick = null,
            ) { Artwork(artist.coverUrl, Modifier.size(48.dp), shape = CircleShape) }
        }
    }
}

/** 6. The top song. */
@Composable
private fun SongSlide(wrapped: WrappedSnapshot, t: State<Float>, nowId: String?) {
    val colors = MaterialTheme.colorScheme
    val top = wrapped.topTracks.firstOrNull() ?: return
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Artwork(top.track.coverUrl, Modifier.size(208.dp), shape = MoonShapes.Hero, large = true, contentDescription = top.track.title)
        Kicker(SimpIcons.MusicNote, "05 · BRANO N.1")
        Line("La tua canzone n.1")
        Statement(top.track.title, if (top.track.title.length > 18) 32 else 44, maxLines = 3)
        Line(top.track.artist, color = colors.onSurfaceVariant, maxLines = 2)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            Figure(counted(top.plays.toLong(), top.playsText, t.value), 32, color = colors.primary)
            Text("ascolti · ${top.timeText}", style = PsytifyText.SECONDARY_BODY, color = colors.onSurfaceVariant, modifier = Modifier.padding(bottom = 4.dp))
        }
        if (nowId == top.track.id) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                Icon(SimpIcons.GraphicEq, contentDescription = null, tint = colors.primary, modifier = Modifier.size(PsytifyLayout.ICON_SMALL))
                MonoMeta("In riproduzione", color = colors.primary)
            }
        }
    }
}

/** 7. The five songs; a tap plays from that one. */
@Composable
private fun SongsSlide(wrapped: WrappedSnapshot, core: PsytifyCore, nowId: String?) {
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Kicker(SimpIcons.QueueMusic, "06 · I TUOI BRANI")
        Statement("I tuoi brani più ascoltati", 32)
        RankHeader("Brano")
        wrapped.topTracks.take(Listed).forEachIndexed { index, item ->
            RankRow(
                rank = index + 1,
                title = item.track.title,
                subtitle = item.track.artist,
                right = item.playsText,
                accent = index == 0 || nowId == item.track.id,
                onClick = { core.wrappedPlay(index.toUInt()) },
            ) { Artwork(item.track.coverUrl, Modifier.size(48.dp), shape = MoonShapes.Soft) }
        }
    }
}

/** The header of a ranked list: what it ranks, and «Ascolti» over the counts. */
@Composable
private fun RankHeader(what: String) {
    Row(Modifier.fillMaxWidth()) {
        MonoMeta(what, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.weight(1f))
        MonoMeta("Ascolti", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A row of a ranked list: the rank in mono, the picture, the name (and who), the count; the first one in the accent. */
@Composable
private fun RankRow(
    rank: Int,
    title: String,
    subtitle: String?,
    right: String,
    accent: Boolean,
    onClick: (() -> Unit)?,
    picture: @Composable () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clip(MoonShapes.Soft).clickable(onClickLabel = "Riproduci da qui", onClick = onClick) else Modifier)
            .height(56.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
    ) {
        Figure("%02d".format(rank), 16, Modifier.width(26.dp), color = if (accent) colors.primary else colors.onSurfaceVariant)
        picture()
        Column(Modifier.weight(1f)) {
            Text(title, style = PsytifyText.TRACK_TITLE.copy(fontSize = 16.sp, lineHeight = 22.sp), color = colors.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) Text(subtitle, style = PsytifyText.SECONDARY_BODY, color = colors.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Figure(right, 14, color = colors.onSurfaceVariant)
    }
}

/** 8. The listening aura, and what the year added up to. */
@Composable
private fun AuraSlide(wrapped: WrappedSnapshot, t: State<Float>) {
    val colors = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Kicker(auraIcon(wrapped.aura), "07 · LA TUA AURA")
        Line("La tua aura d'ascolto")
        Statement(wrapped.auraLabel, 44, color = colors.primary)
        Line(wrapped.auraDescription, maxLines = 4)
        Spacer(Modifier.height(PsytifyLayout.S2))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S5)) {
            AuraCell(SimpIcons.Speaker, "${(wrapped.losslessPercent.toLong() * t.value).toLong()}%", "Lossless", Modifier.weight(1f))
            AuraCell(SimpIcons.Groups, counted(wrapped.uniqueArtists.toLong(), wrapped.uniqueArtistsText, t.value), "Artisti", Modifier.weight(1f))
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S5)) {
            AuraCell(SimpIcons.MusicNote, counted(wrapped.uniqueTracks.toLong(), wrapped.uniqueTracksText, t.value), "Brani diversi", Modifier.weight(1f))
            AuraCell(SimpIcons.Headphones, counted(wrapped.totalPlays.toLong(), wrapped.playsText, t.value), "Ascolti", Modifier.weight(1f))
        }
    }
}

@Composable
private fun AuraCell(icon: ImageVector, value: String, label: String, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    Column(modifier, verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(colors.outlineVariant))
        Spacer(Modifier.height(PsytifyLayout.S2))
        Icon(icon, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON))
        Figure(value, 28)
        MonoMeta(label, color = colors.onSurfaceVariant, maxLines = 2)
    }
}

/** 9. The summary card, and what to do with it: save the songs as a playlist, or listen again. */
@Composable
private fun SummarySlide(wrapped: WrappedSnapshot, core: PsytifyCore, onRestart: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val artist = wrapped.topArtists.firstOrNull()
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .clip(MoonShapes.Hero)
                .background(colors.surfaceContainer)
                .padding(PsytifyLayout.S4),
            verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S3),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S3)) {
                if (artist != null) Artwork(artist.coverUrl, Modifier.size(56.dp), shape = CircleShape, contentDescription = artist.name)
                Column(Modifier.weight(1f)) {
                    MonoMeta("Il tuo ${wrapped.year}", color = colors.primary)
                    Text(artist?.name ?: "In musica", style = PsytifyText.SECTION_TITLE, color = colors.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
                Stat(wrapped.minutesText, "Minuti", Modifier.weight(1f))
                Stat(wrapped.playsText, "Ascolti", Modifier.weight(1f))
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(colors.outlineVariant))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
                SummaryList("Artisti", wrapped.topArtists.take(Listed).map { it.name }, Modifier.weight(1f))
                SummaryList("Brani", wrapped.topTracks.take(Listed).map { it.track.title }, Modifier.weight(1f))
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                Icon(auraIcon(wrapped.aura), contentDescription = null, tint = colors.primary, modifier = Modifier.size(PsytifyLayout.ICON))
                Text(wrapped.auraLabel, style = PsytifyText.TRACK_TITLE, color = colors.primary)
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
            PillButton("Salva come playlist", onClick = core::wrappedSavePlaylist, icon = SimpIcons.PlaylistAdd, enabled = wrapped.canSave)
            PillButton(
                "Riascolta",
                onClick = {
                    onRestart()
                    core.wrappedPlay(0u)
                },
                icon = SimpIcons.RestartAlt,
                filled = false,
                enabled = wrapped.canSave,
            )
        }
    }
}

@Composable
private fun SummaryList(title: String, items: List<String>, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    Column(modifier, verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S1)) {
        MonoMeta(title, color = colors.onSurfaceVariant)
        items.forEachIndexed { index, name ->
            Row(horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2)) {
                Figure("${index + 1}", 12, Modifier.width(12.dp), color = if (index == 0) colors.primary else colors.onSurfaceVariant)
                Text(name, style = PsytifyText.SECONDARY_BODY, color = colors.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Nothing listened yet: one calm slide and no numbers. */
@Composable
private fun EmptySlide() {
    val colors = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(PsytifyLayout.S4)) {
        Icon(SimpIcons.Headphones, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(40.dp))
        Statement("Ascolta un po' di musica e torna qui", 40)
        Line("Il tuo Wrapped si costruisce con gli ascolti dell'anno: niente numeri finché non ce ne sono.")
    }
}
