// Started from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/player/NowPlayingScreen.kt (the sheet,
// the artwork pager and its two-way sync with the player) and
// ui/screen/player/content/NowPlayingContentSpotify.kt (the lyrics card and the synced lines).
// Changes: data from Psytify's core (`PlaybackSnapshot`, the queue pages, `LyricsSnapshot` with the
// core's lyrics cursor, the artwork palette); drawn as Psytify's Moonlit stage (D-017): the cover on its own,
// flat (D-019, D-021), the wave seek line, the hybrid transport around the play pill (D-020), the lyrics
// first under it (D-022) and «Dopo» as the queue's slim line; no canvas, Apple Music artwork, cast, comments, sleep timer sheet, share-lyrics, translated lyrics
// or artist card; the video is Psytify's media slot; the sheet's menu is the core's track menu.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Playback
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyM3Colors
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.LyricLine
import dev.psytify.app.rust.LyricsCursor
import dev.psytify.app.rust.LyricsSnapshot
import dev.psytify.app.rust.LyricsStatus
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.RepeatMode
import dev.psytify.app.rust.TrackItem
import dev.psytify.app.rust.VideoSnapshot
import dev.psytify.app.rust.formatClock
import dev.psytify.app.ui.LyricsOrClip
import dev.psytify.app.ui.clipFailed
import dev.psytify.app.ui.offersClip
import dev.psytify.app.ui.QueueList
import dev.psytify.app.ui.icon.Favorite
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.Fullscreen
import dev.psytify.app.ui.icon.Lyrics
import dev.psytify.app.ui.icon.OpenInFull
import dev.psytify.app.ui.icon.KeyboardArrowDown
import dev.psytify.app.ui.icon.MoreVert
import dev.psytify.app.ui.icon.Movie
import dev.psytify.app.ui.icon.QueueMusic
import dev.psytify.app.ui.icon.Repeat
import dev.psytify.app.ui.icon.RepeatOne
import dev.psytify.app.ui.icon.Shuffle
import dev.psytify.app.ui.icon.SimpIcons
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.withContext


/** A little past the cursor's next change, so the core already sees the new line. */
/** How long a seek's target stays on the line if the core never answers. */
private const val SEEK_HOLD_MS = 1500L

private const val WAKE_MARGIN_MS = 20L

/** The stage cover's largest side, and the least room beside it (D-021: no arch, so the cover keeps the gutter). */
private val StageCoverMax = 340.dp
private val StageSideRoom = PsytifyLayout.S6

/** The touch side of previous and next beside the play pill, and the one glyph size of the transport (D-020). */
private val SkipButton = 52.dp

/** The lyrics card's lines: about five verses (D-022). */
private val LyricsCardBody = 220.dp
private val TransportGlyph = 26.dp

/**
 * Now Playing as a full-height sheet on the page's black, without a handle; pulling it down closes it. Its
 * content is the Moonlit stage ([NowPlayingStage]).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NowPlayingSheet(
    playback: Playback,
    core: PsytifyCore,
    clipOn: Boolean,
    onClipOn: (Boolean) -> Unit,
    onDismiss: () -> Unit,
    onMenu: (MenuView) -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = PsytifyM3Colors.PLAYER_BACKDROP,
        dragHandle = null,
        scrimColor = MaterialTheme.colorScheme.scrim.copy(alpha = 0.5f),
        shape = RectangleShape,
        contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
    ) {
        ForceDarkContent {
            NowPlayingStage(playback, core, clipOn, onClipOn, onDismiss, onMenu)
        }
    }
}

/**
 * The stage (D-017): the cover (a pager over the queue) on its own, flat, with no light (D-019) and no arch or
 * moon around it (D-021); the title in display type, the artist and a mono line, the heart; the
 * wave seek line with its times; the transport around the dark play pill (D-020); then the lyrics first (D-022): a
 * flat card right under the transport whose tap, or its «Ingrandisci» button, opens the full-screen lyrics; and
 * «Dopo», demoted to one slim line under the card that opens the queue. Everything under the cover keeps the cover's
 * edges.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun NowPlayingStage(
    playback: Playback,
    core: PsytifyCore,
    clipOn: Boolean,
    onClipOn: (Boolean) -> Unit,
    onDismiss: () -> Unit,
    onMenu: (MenuView) -> Unit,
    modifier: Modifier = Modifier,
) {
    val snapshot = playback.snapshot
    val track = snapshot.track ?: return
    val video by CoreHub.video.collectAsStateWithLifecycle()
    val lyrics by CoreHub.lyrics.collectAsStateWithLifecycle()
    // Lyrics are asked of the core only while the sheet is in front.
    LifecycleStartEffect(core) {
        core.showLyrics(true)
        onStopOrDispose { core.showLyrics(false) }
    }
    var showQueue by remember { mutableStateOf(false) }
    var fullLyrics by remember { mutableStateOf(false) }
    var fullVideo by remember { mutableStateOf(false) }
    val cursor = rememberLyricsCursor(lyrics, playback, core)
    val menu = {
        snapshot.queuePosition?.let { position -> core.queueMenu(snapshot.queueVersion, position)?.let(onMenu) }
    }
    // «Dopo»: the entry after the current one, asked of the core's queue.
    var next by remember(snapshot.queueVersion) { mutableStateOf<TrackItem?>(null) }
    LaunchedEffect(snapshot.queueVersion, snapshot.queuePosition, snapshot.queueLength) {
        val after = snapshot.queuePosition?.plus(1u)
        next = if (after == null || after >= snapshot.queueLength) {
            null
        } else {
            withContext(Dispatchers.Default) { core.queuePage(after, 1u) }.entries.firstOrNull()?.track
        }
    }

    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .background(PsytifyM3Colors.PLAYER_BACKDROP)
            .semantics { paneTitle = "In riproduzione" },
    ) {
        val cover = min(maxWidth - StageSideRoom * 2, StageCoverMax)
        val inset = (maxWidth - cover) / 2
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            Spacer(Modifier.windowInsetsPadding(WindowInsets.statusBars))
            StageTopBar(
                album = track.album ?: track.artist,
                clip = video.offersClip() && !video.clipFailed(),
                clipOn = clipOn,
                onDismiss = onDismiss,
                onFullVideo = { fullVideo = true },
                onMenu = { menu() },
            )
            // The cover stands on its own, flat (D-019), with no arch or moon around it (D-021).
            Spacer(Modifier.height(PsytifyLayout.S4))
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                ArtworkPager(
                    playback = playback,
                    core = core,
                    cover = cover,
                    // The cover stays a cover: the clip takes the lyrics' place instead (D-027).
                    clip = null,
                )
            }
            Spacer(Modifier.height(PsytifyLayout.S6))
            Column(Modifier.padding(horizontal = inset)) {
                StageTitle(
                    track = track,
                    meta = listOfNotNull(
                        track.album,
                        snapshot.queuePosition?.let { "%02d/%02d".format(it.toInt() + 1, snapshot.queueLength.toInt()) },
                    ).joinToString(" · "),
                    liked = snapshot.liked,
                    onLike = { core.toggleLike() },
                    onArtist = { menu() },
                )
                Spacer(Modifier.height(PsytifyLayout.S4))
                PlaybackControls(playback, core)
                Spacer(Modifier.height(PsytifyLayout.S3))
                Transport(
                    playing = snapshot.state is PlayerState.Playing,
                    loading = snapshot.state is PlayerState.Loading,
                    shuffle = snapshot.shuffle,
                    repeat = snapshot.repeat,
                    hasNext = snapshot.hasNext,
                ) { action -> core.playback(action) }
                // The lyrics first (D-022), then «Dopo» as the queue's line.
                Spacer(Modifier.height(PsytifyLayout.S4))
                LyricsCard(
                    lyrics,
                    cursor,
                    onExpand = { fullLyrics = true },
                    video = video,
                    clipOn = clipOn,
                    onClipOn = onClipOn,
                    // One decoder at a time: not while a full-screen view of this sheet shows the clip.
                    clipActive = !fullLyrics && !fullVideo,
                    playback = playback,
                    core = core,
                )
                Spacer(Modifier.height(PsytifyLayout.S2))
                NextLine(next, onOpen = { showQueue = true })
            }
            Spacer(Modifier.navigationBarsPadding().height(PsytifyLayout.S6))
        }
    }
    if (fullLyrics) {
        FullscreenLyrics(
            playback,
            core,
            lyrics,
            cursor,
            onQueue = {
                fullLyrics = false
                showQueue = true
            },
        ) { fullLyrics = false }
    }
    if (fullVideo) {
        // The slot under the sheet gives the clip up: the core's video request is one switch.
        val before = remember { clipOn }
        LaunchedEffect(Unit) { onClipOn(false) }
        FullscreenVideo(playback, core) {
            fullVideo = false
            onClipOn(before)
        }
    }
    if (showQueue) QueueSheet(core, snapshot.queueVersion, snapshot.state is PlayerState.Playing, onMenu) { showQueue = false }
}

/** The stage's top row: close, «In ascolto» over the album, the clip's switches when it has one, «Altro». */
@Composable
private fun StageTopBar(
    album: String,
    clip: Boolean,
    clipOn: Boolean,
    onDismiss: () -> Unit,
    onFullVideo: () -> Unit,
    onMenu: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().height(PsytifyLayout.S8).padding(horizontal = PsytifyLayout.S2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        QuietIcon(SimpIcons.KeyboardArrowDown, "Chiudi il player", onDismiss)
        Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
            MonoMeta("In ascolto")
            Text(
                album,
                style = PsytifyText.SECONDARY_BODY,
                color = colors.onSurface,
                maxLines = 1,
                textAlign = TextAlign.Center,
                modifier = Modifier.titleMarquee(),
            )
        }
        // The clip's own switch is on the lyrics card (D-027); here only its full screen.
        if (clip && clipOn) QuietIcon(SimpIcons.Fullscreen, "Video a schermo intero", onFullVideo)
        QuietIcon(SimpIcons.MoreVert, "Altro", onMenu)
    }
}

/** A plain icon button of the stage (48 dp, no container). */
@Composable
private fun QuietIcon(icon: ImageVector, label: String, onClick: () -> Unit) {
    RoundIconButton(
        icon,
        label,
        onClick,
        size = PsytifyLayout.S7,
        container = Color.Transparent,
        iconSize = PsytifyLayout.ICON + 4.dp,
    )
}

/**
 * The cover pager: one page per queue entry, the current one in the middle, each cover at `HERO`. A swipe that
 * settles on another page plays it (a neighbour is Next / Previous); a track change from elsewhere scrolls the
 * pager there. Repeat-one locks it.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ArtworkPager(
    playback: Playback,
    core: PsytifyCore,
    cover: Dp,
    clip: (@Composable (Dp) -> Unit)?,
) {
    val snapshot = playback.snapshot
    val total = snapshot.queueLength.toInt().coerceAtLeast(1)
    val current = snapshot.queuePosition?.toInt() ?: 0
    val pager = rememberPagerState(initialPage = current.coerceIn(0, total - 1), pageCount = { total })
    var animating by remember { mutableStateOf(false) }
    var pendingSwipe by remember { mutableStateOf(false) }
    val covers = remember(snapshot.queueVersion) { mutableStateMapOf<Int, String?>() }
    LaunchedEffect(pager) {
        snapshotFlow { pager.isScrollInProgress to animating }.collect { (scrolling, programmatic) ->
            if (scrolling && !programmatic) pendingSwipe = true
        }
    }
    LaunchedEffect(current) {
        if (!pendingSwipe && current in 0 until total && current != pager.currentPage) {
            animating = true
            try {
                if (abs(current - pager.currentPage) <= 1) pager.animateScrollToPage(current) else pager.scrollToPage(current)
            } finally {
                animating = false
            }
        }
    }
    val latestCurrent by rememberUpdatedState(current)
    LaunchedEffect(pager) {
        snapshotFlow { pager.settledPage }.distinctUntilChanged().collect { settled ->
            if (animating || !pendingSwipe) return@collect
            pendingSwipe = false
            val from = latestCurrent
            when {
                settled == from -> {}
                settled == from + 1 -> core.playback(PlaybackAction.Next)
                settled == from - 1 -> core.playback(PlaybackAction.Previous)
                else -> core.playback(PlaybackAction.PlayAt(settled.toUInt()))
            }
        }
    }
    HorizontalPager(
        state = pager,
        modifier = Modifier.fillMaxWidth().height(cover),
        beyondViewportPageCount = 1,
        userScrollEnabled = snapshot.repeat != RepeatMode.ONE && total > 1,
    ) { page ->
        val isCurrent = page == current
        val url = if (isCurrent) {
            snapshot.track?.coverUrl
        } else {
            LaunchedEffect(page, snapshot.queueVersion) {
                if (!covers.containsKey(page)) {
                    val entry = withContext(Dispatchers.Default) { core.queuePage(page.toUInt(), 1u) }
                    covers[page] = entry.entries.firstOrNull()?.track?.coverUrl
                }
            }
            covers[page]
        }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            if (isCurrent && clip != null) {
                Box(Modifier.size(cover).clip(MoonShapes.Hero)) { clip(cover) }
            } else {
                Artwork(url, Modifier.size(cover), shape = MoonShapes.Hero, large = isCurrent)
            }
        }
    }
}

/** The title in display type (a marquee when long), the artist (the track's menu), the mono line, the heart. */
@Composable
private fun StageTitle(track: TrackItem, meta: String, liked: Boolean, onLike: () -> Unit, onArtist: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = false) { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                track.title,
                style = PsytifyText.DISPLAY,
                maxLines = 1,
                color = colors.onSurface,
                modifier = Modifier.fillMaxWidth().titleMarquee(),
            )
            Text(
                track.artist,
                style = PsytifyText.SECTION_TITLE.copy(fontWeight = FontWeight.Medium),
                maxLines = 1,
                color = colors.onSurface,
                modifier = Modifier.titleMarquee().clickable(onClickLabel = "Altro sul brano", onClick = onArtist),
            )
            if (meta.isNotEmpty()) {
                Spacer(Modifier.height(PsytifyLayout.S1))
                MonoMeta(meta)
            }
        }
        Spacer(Modifier.width(PsytifyLayout.S3))
        RoundIconButton(
            if (liked) SimpIcons.Favorite else SimpIcons.FavoriteBorder,
            if (liked) "Togli dai preferiti" else "Aggiungi ai preferiti",
            onLike,
            tint = colors.onSurface,
            state = if (liked) "nei preferiti" else null,
        )
    }
}

/**
 * The wave seek line (D-017) and its two times; the wave stands still when paused or with reduced motion.
 * [straight] draws a thin straight line instead (the full-screen lyrics, D-023).
 */
@Composable
internal fun PlaybackControls(playback: Playback, core: PsytifyCore, straight: Boolean = false) {
    val snapshot = playback.snapshot
    val duration = snapshot.track?.durationMs?.toLong() ?: 0L
    val still = LocalReduceMotion.current
    val moving by rememberPlaybackPosition(playback)
    var scrub by remember { mutableStateOf<Float?>(null) }
    // A seek stays on its target until the core answers with the new position: the line does not fall back to the
    // old one for the moment in between.
    LaunchedEffect(playback) { scrub = null }
    var released by remember { mutableIntStateOf(0) }
    LaunchedEffect(released) {
        if (released > 0) {
            delay(SEEK_HOLD_MS)
            scrub = null
        }
    }
    val position = scrub?.let { (it * duration).toLong() } ?: moving
    val fraction = if (duration > 0) (position.toFloat() / duration).coerceIn(0f, 1f) else 0f
    val colors = MaterialTheme.colorScheme
    if (snapshot.state is PlayerState.Loading) {
        Box(Modifier.fillMaxWidth().height(PsytifyLayout.S7), contentAlignment = Alignment.Center) {
            ThinProgress(0f, Modifier.semantics { contentDescription = "Carico il brano" })
        }
    } else {
        WaveSeek(
            fraction = fraction,
            moving = snapshot.running && !still && !straight,
            straight = straight,
            color = colors.onSurface,
            label = "Posizione, ${formatClock(position.toULong())} di ${formatClock(duration.toULong())}",
            onScrub = { scrub = it },
            onSeek = { target ->
                if (duration > 0) {
                    core.playback(PlaybackAction.SeekTo((target * duration).toLong().toULong()))
                    scrub = target
                    released++
                }
            },
        )
    }
    // The times sit close under the line (its 48 dp touch band leaves room above them).
    Row(Modifier.fillMaxWidth().offset(y = -PsytifyLayout.S2).clearAndSetSemantics {}) {
        Text(formatClock(position.toULong()), style = PsytifyText.NUMERIC, color = colors.onSurfaceVariant, modifier = Modifier.weight(1f))
        Text(formatClock(duration.toULong()), style = PsytifyText.NUMERIC, color = colors.onSurfaceVariant, textAlign = TextAlign.End, modifier = Modifier.weight(1f))
    }
}

/**
 * The transport (D-020, the owner's hybrid bar): shuffle and repeat as quiet circles (filled while on), previous
 * and next as light outline glyphs in the secondary text colour with no fill, the play pill in the middle (the one
 * filled control, `surface-elevated` on the stage's black, its glyph in the primary text colour). Flat: no halo.
 */
@Composable
private fun Transport(
    playing: Boolean,
    loading: Boolean,
    shuffle: Boolean,
    repeat: RepeatMode,
    hasNext: Boolean,
    send: (PlaybackAction) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val toggle = { on: Boolean -> if (on) colors.surfaceContainerHighest else Color.Transparent }
    Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RoundIconButton(
            SimpIcons.Shuffle,
            "Riproduzione casuale",
            { send(PlaybackAction.ToggleShuffle) },
            container = toggle(shuffle),
            tint = if (shuffle) colors.onSurface else colors.onSurfaceVariant,
            iconSize = TransportGlyph,
            state = if (shuffle) "attiva" else "disattivata",
        )
        LightSkipButton(next = false, onClick = { send(PlaybackAction.Previous) }, size = SkipButton, iconSize = TransportGlyph)
        PlayPill(
            playing = playing,
            loading = loading,
            container = colors.surfaceContainerHighest,
            onClick = { send(PlaybackAction.Toggle) },
            size = PlayPillLarge,
            iconSize = TransportGlyph + 2.dp,
        )
        LightSkipButton(next = true, onClick = { send(PlaybackAction.Next) }, size = SkipButton, iconSize = TransportGlyph, enabled = hasNext)
        RoundIconButton(
            if (repeat == RepeatMode.ONE) SimpIcons.RepeatOne else SimpIcons.Repeat,
            "Ripeti",
            { send(PlaybackAction.CycleRepeat) },
            container = toggle(repeat != RepeatMode.OFF),
            tint = if (repeat != RepeatMode.OFF) colors.onSurface else colors.onSurfaceVariant,
            iconSize = TransportGlyph,
            state = when (repeat) {
                RepeatMode.OFF -> "disattivato"
                RepeatMode.ALL -> "tutta la coda"
                RepeatMode.ONE -> "questo brano"
            },
        )
    }
}

/**
 * «Dopo» folded into the queue's entry (D-022): one slim 48 dp line under the lyrics, the queue glyph, the mono label,
 * the next title and its artist (or the end of the queue); a tap opens the queue.
 */
@Composable
private fun NextLine(next: TrackItem?, onOpen: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = PsytifyLayout.S7)
            .clip(MoonShapes.Pill)
            .clickable(onClickLabel = "Apri la coda", onClick = onOpen)
            .padding(horizontal = PsytifyLayout.S1),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S2),
    ) {
        Icon(SimpIcons.QueueMusic, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(PsytifyLayout.ICON))
        MonoMeta("Dopo")
        if (next != null) {
            Text(
                next.title,
                style = PsytifyText.TRACK_TITLE,
                color = colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            Text(
                next.artist,
                style = PsytifyText.SECONDARY_BODY,
                color = colors.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
        } else {
            Text(
                "Fine della coda",
                style = PsytifyText.SECONDARY_BODY,
                color = colors.onSurfaceVariant,
                maxLines = 1,
                modifier = Modifier.weight(1f),
            )
        }
    }
}

/**
 * Where the lyrics are: asked of the core now, then again just after the change it names; a new
 * snapshot or a pause starts over. In the background nothing wakes.
 */
@Composable
internal fun rememberLyricsCursor(lyrics: LyricsSnapshot?, playback: Playback, core: PsytifyCore): LyricsCursor {
    val version = lyrics?.version ?: 0UL
    val synced = lyrics?.status is LyricsStatus.Synced
    var cursor by remember(version) { mutableStateOf(LyricsCursor(null, 0u, null)) }
    LaunchedEffect(version, playback, synced) {
        if (!synced) return@LaunchedEffect
        while (true) {
            val next = core.lyricsCursor(version, playback.positionMs().toULong())
            cursor = next
            if (!playback.snapshot.running) break
            val wait = next.nextChangeMs ?: break
            delay(wait.toLong() + WAKE_MARGIN_MS)
        }
    }
    return cursor
}

/**
 * The lyrics first (D-022): a flat card on `surface-container` right under the transport, «Testo» and «Ingrandisci»
 * (48 dp) over the synced lines, the current one `text-primary` and the others `text-secondary`. A tap anywhere on it
 * opens the full-screen lyrics; there a tap on a verse seeks. Without lyrics it is one quiet line.
 */
@Composable
private fun LyricsCard(
    lyrics: LyricsSnapshot?,
    cursor: LyricsCursor,
    onExpand: () -> Unit,
    video: VideoSnapshot?,
    clipOn: Boolean,
    onClipOn: (Boolean) -> Unit,
    clipActive: Boolean,
    playback: Playback,
    core: PsytifyCore,
) {
    val colors = MaterialTheme.colorScheme
    val status = lyrics?.status
    // The clip takes the words' place when the track has a suitable one and the person has not chosen the lyrics.
    val offered = video.offersClip()
    val clipWanted = offered && !video.clipFailed() && clipOn && clipActive
    var framed by remember { mutableStateOf(false) }
    val clipShown = clipWanted && framed
    val tall = status is LyricsStatus.Synced || status is LyricsStatus.Plain || clipWanted
    Column(
        Modifier
            .fillMaxWidth()
            .clip(MoonShapes.Tile)
            .background(colors.surfaceContainer)
            .clickable(onClickLabel = "Ingrandisci il testo", onClick = onExpand)
            .padding(start = PsytifyLayout.S4, end = PsytifyLayout.S1, top = PsytifyLayout.S1, bottom = PsytifyLayout.S4),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (clipShown) "Videoclip" else "Testo",
                style = PsytifyText.SECTION_TITLE,
                color = colors.onSurface,
                modifier = Modifier.weight(1f),
            )
            if (offered) {
                // The way back to the lyrics, and to the clip again (a clip that did not open is tried again).
                val failed = video.clipFailed()
                QuietIcon(
                    if (clipOn && !failed) SimpIcons.Lyrics else SimpIcons.Movie,
                    when {
                        failed -> "Riprova il videoclip"
                        clipOn -> "Mostra il testo"
                        else -> "Mostra il videoclip"
                    },
                ) { if (failed) core.retryVideo() else onClipOn(!clipOn) }
            }
            QuietIcon(SimpIcons.OpenInFull, if (clipShown) "Ingrandisci il videoclip" else "Ingrandisci il testo", onExpand)
        }
        Box(
            Modifier
                .fillMaxWidth()
                .then(if (tall) Modifier.height(LyricsCardBody) else Modifier)
                .padding(end = PsytifyLayout.S3),
        ) {
            LyricsOrClip(video, clipOn && clipActive, playback, core, Modifier.fillMaxSize(), onClipShown = { framed = it }) {
                when (status) {
                    null, LyricsStatus.Loading -> LyricsNote("Carico il testo…")
                    LyricsStatus.NoTrack -> LyricsNote("Scegli un brano per leggere il testo.")
                    LyricsStatus.Missing -> LyricsNote("Nessun testo per questo brano.")
                    is LyricsStatus.Failed -> LyricsNote(status.message)
                    is LyricsStatus.Plain -> Text(
                        status.text,
                        style = PsytifyText.BODY,
                        color = colors.onSurfaceVariant,
                        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
                    )
                    is LyricsStatus.Synced -> SyncedLines(status.lines, cursor)
                }
            }
        }
    }
}

@Composable
internal fun LyricsNote(text: String) {
    Text(text, style = PsytifyText.BODY, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/**
 * The card's synced lines: the current one `text-primary`, the others `text-secondary`, one verse of context above
 * it; the list follows the cursor (a jump under reduced motion). The card owns the tap, so a verse does not seek here.
 */
@Composable
private fun SyncedLines(lines: List<LyricLine>, cursor: LyricsCursor) {
    val list = rememberLazyListState()
    val current = cursor.line?.toInt()
    val still = LocalReduceMotion.current
    LaunchedEffect(current) {
        val target = ((current ?: 0) - 1).coerceAtLeast(0)
        if (still) list.scrollToItem(target) else list.animateScrollToItem(target)
    }
    LazyColumn(Modifier.fillMaxSize(), state = list, userScrollEnabled = false) {
        itemsIndexed(lines, key = { index, _ -> index }) { index, line ->
            val active = index == current
            Text(
                if (line.pause) "…" else line.text,
                style = PsytifyText.SECTION_TITLE.copy(fontSize = PsytifyText.PAGE_TITLE.fontSize * 0.8f, lineHeight = PsytifyText.PAGE_TITLE.lineHeight),
                color = if (active) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
            )
        }
    }
}

/** The queue in a sheet over Now Playing: a plain title over the rows. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QueueSheet(core: PsytifyCore, queueVersion: ULong, playing: Boolean, onMenu: (MenuView) -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Text(
            "Coda",
            style = PsytifyText.SECTION_TITLE,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = PhoneGutter, vertical = PsytifyLayout.S2),
        )
        QueueList(core, queueVersion, playing = playing, onMenu = onMenu, modifier = Modifier.fillMaxWidth().height(480.dp))
    }
}
