// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/screen/player/NowPlayingScreen.kt (the sheet,
// the palette colour, the artwork pager and its two-way sync with the player) and
// ui/screen/player/content/NowPlayingContentSpotify.kt (the default "Spotify" content: gradient over the
// backdrop, top bar, artwork, current lyric line, NowPlayingTrackInfoRow, SpotifyPlaybackControls, the
// bottom row and the lyrics card).
// Changes: data from Psytify's core (`PlaybackSnapshot`, the queue pages, `LyricsSnapshot` with the
// core's lyrics cursor, `ArtworkTheme.player` as the palette colour); no canvas, Apple Music artwork,
// cast, comments, sleep timer sheet, share-lyrics, translated lyrics or artist card; the video is
// Psytify's media slot; the sheet's menu is the core's track menu.
package dev.psytify.app.ui.m3

import android.os.SystemClock
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.psytify.app.core.CoreHub
import dev.psytify.app.core.Playback
import dev.psytify.app.design.ArtworkShape
import dev.psytify.app.design.ForceDarkContent
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.LocalUiStyle
import dev.psytify.app.design.PsytifyM3Colors
import dev.psytify.app.design.PsytifyM3Motion
import dev.psytify.app.design.argbColor
import dev.psytify.app.design.artworkTintsApp
import dev.psytify.app.design.rememberArtworkTheme
import dev.psytify.app.rust.LyricLine
import dev.psytify.app.rust.LyricsCursor
import dev.psytify.app.rust.LyricsSnapshot
import dev.psytify.app.rust.LyricsStatus
import dev.psytify.app.rust.MenuView
import dev.psytify.app.rust.PlaybackAction
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.PsytifyCore
import dev.psytify.app.rust.RepeatMode
import dev.psytify.app.rust.StyleChoice
import dev.psytify.app.rust.formatClock
import dev.psytify.app.ui.MediaSlot
import dev.psytify.app.ui.QueueList
import dev.psytify.app.ui.icon.Fullscreen
import dev.psytify.app.ui.icon.Info
import dev.psytify.app.ui.icon.KeyboardArrowDown
import dev.psytify.app.ui.icon.MoreVert
import dev.psytify.app.ui.icon.Movie
import dev.psytify.app.ui.icon.MovieOff
import dev.psytify.app.ui.icon.PlaylistAdd
import dev.psytify.app.ui.icon.QueueMusic
import dev.psytify.app.ui.icon.SimpIcons
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.withContext

/** The times move once a second at most; a quarter keeps them on the second. */
private const val TICK_MS = 250L

/** A little past the cursor's next change, so the core already sees the new line. */
private const val WAKE_MARGIN_MS = 20L

/**
 * Now Playing as the reference design opens it: a full-height sheet, black, without a handle; pulling it down
 * closes it. Its content is the "Spotify" style.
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
        containerColor = Color.Black,
        dragHandle = null,
        scrimColor = Color.Black.copy(alpha = 0.5f),
        shape = RectangleShape,
        contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
    ) {
        ForceDarkContent {
            NowPlayingContentSpotify(playback, core, clipOn, onClipOn, onDismiss, onMenu)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
private fun NowPlayingContentSpotify(
    playback: Playback,
    core: PsytifyCore,
    clipOn: Boolean,
    onClipOn: (Boolean) -> Unit,
    onDismiss: () -> Unit,
    onMenu: (MenuView) -> Unit,
) {
    val snapshot = playback.snapshot
    val track = snapshot.track ?: return
    val density = LocalDensity.current
    val still = LocalReduceMotion.current
    val video by CoreHub.video.collectAsStateWithLifecycle()
    val lyrics by CoreHub.lyrics.collectAsStateWithLifecycle()
    // Lyrics are asked of the core only while the sheet is in front.
    LifecycleStartEffect(core) {
        core.showLyrics(true)
        onStopOrDispose { core.showLyrics(false) }
    }
    val theme = rememberArtworkTheme(track.coverUrl)
    // AMOLED is true black: no artwork glow.
    val amoled = LocalUiStyle.current == StyleChoice.AMOLED
    val startColor by animateColorAsState(
        theme?.takeIf { !amoled }?.let { argbColor(it.player) }
            ?: if (amoled) {
                PsytifyM3Colors.PLAYER_BACKDROP
            } else if (!artworkTintsApp()) {
                MaterialTheme.colorScheme.primaryContainer
            } else {
                Color.Black
            },
        animationSpec = if (still) snap() else tween(PsytifyM3Motion.COLOR_FADE_MS),
        label = "playerGradient",
    )
    val endColor = PsytifyM3Colors.PLAYER_BACKDROP
    var showQueue by remember { mutableStateOf(false) }
    var fullLyrics by remember { mutableStateOf(false) }
    var fullVideo by remember { mutableStateOf(false) }
    val cursor = rememberLyricsCursor(lyrics, playback, core)

    val screenHeightPx = LocalWindowInfo.current.containerSize.height
    val screenHeight = with(density) { screenHeightPx.toDp() }
    var topAppBarHeight by remember { mutableIntStateOf(0) }
    var artworkHeight by remember { mutableIntStateOf(0) }
    var infoHeight by remember { mutableIntStateOf(0) }
    val minimumPadding = 30
    val middlePadding = remember(topAppBarHeight, artworkHeight, infoHeight, screenHeight) {
        if (topAppBarHeight > 0 && artworkHeight > 0 && infoHeight > 0) {
            ((screenHeight.value.toInt() - topAppBarHeight - artworkHeight - infoHeight - minimumPadding) / 2)
                .coerceAtLeast(minimumPadding)
        } else {
            minimumPadding
        }
    }
    val menu = {
        snapshot.queuePosition?.let { position -> core.queueMenu(snapshot.queueVersion, position)?.let(onMenu) }
    }

    Box(Modifier.semantics { paneTitle = "In riproduzione" }) {
        Column(
            Modifier
                .verticalScroll(rememberScrollState())
                .background(endColor)
                .drawBehind {
                    val area = Size(size.width, screenHeightPx.toFloat())
                    drawRect(
                        brush = Brush.linearGradient(listOf(startColor, endColor), start = GradientCw135.start, end = GradientCw135.end),
                        size = area,
                    )
                    drawRect(
                        brush = smoothScrimBrush(from = endColor.copy(alpha = 0f), to = endColor, startY = 0f, endY = area.height * 0.95f),
                        size = area,
                    )
                },
        ) {
            Box(Modifier.fillMaxWidth()) {
                ArtworkPager(
                    playback = playback,
                    core = core,
                    height = screenHeight,
                    topSpace = with(density) { topAppBarHeight.toDp() },
                    middlePadding = middlePadding.dp,
                    clip = if (clipOn && video?.hasClip == true) {
                        { side -> MediaSlot(track, video, clipOn, onClipOn, playback, core, side) }
                    } else {
                        null
                    },
                    spotColor = startColor,
                )
                CenterAlignedTopAppBar(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.TopCenter)
                        .onGloballyPositioned { topAppBarHeight = with(density) { it.size.height.toDp().value.toInt() } }
                        .padding(top = with(density) { WindowInsets.statusBars.getTop(density).toDp() }),
                    colors = TopAppBarDefaults.topAppBarColors().copy(containerColor = Color.Transparent),
                    windowInsets = WindowInsets(0, 0, 0, 0),
                    title = {
                        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                            Text("IN RIPRODUZIONE", style = MaterialTheme.typography.bodyMedium, color = Color.White)
                            Text(
                                track.album ?: track.artist,
                                style = MaterialTheme.typography.labelMedium,
                                color = Color.White,
                                textAlign = TextAlign.Center,
                                maxLines = 1,
                                modifier = Modifier.fillMaxWidth().titleMarquee(),
                            )
                        }
                    },
                    navigationIcon = {
                        IconButton(onClick = onDismiss) {
                            Icon(SimpIcons.KeyboardArrowDown, contentDescription = "Chiudi il player", tint = Color.White)
                        }
                    },
                    actions = {
                        IconButton(onClick = { menu() }) {
                            Icon(SimpIcons.MoreVert, contentDescription = "Altro", tint = Color.White)
                        }
                    },
                )
                Column {
                    Spacer(Modifier.height(with(density) { topAppBarHeight.toDp() }))
                    Spacer(Modifier.animateContentSize().height(middlePadding.dp).fillMaxWidth())
                    Spacer(
                        Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 20.dp)
                            .onGloballyPositioned { artworkHeight = with(density) { it.size.height.toDp().value.toInt() } }
                            .aspectRatio(1f),
                    )
                    Box(Modifier.animateContentSize().height(middlePadding.dp).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        val synced = (lyrics?.status as? LyricsStatus.Synced)?.lines
                        val line = cursor.line?.toInt()?.let { synced?.getOrNull(it)?.text }.orEmpty()
                        Crossfade(line, animationSpec = tween(300), label = "inlineLyricLine") { text ->
                            Text(
                                text,
                                style = MaterialTheme.typography.labelSmall,
                                color = Color.White,
                                maxLines = 1,
                                textAlign = TextAlign.Center,
                                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp).titleMarquee(),
                            )
                        }
                    }
                    Column(Modifier.onGloballyPositioned { infoHeight = with(density) { it.size.height.toDp().value.toInt() } }) {
                        TrackInfoRow(track.title, track.artist, snapshot.liked, onLike = { core.toggleLike() }, onArtist = { menu() })
                        PlaybackControls(playback, core)
                        PlayerControlLayout(
                            ControlState(
                                isPlaying = snapshot.state is PlayerState.Playing,
                                isShuffle = snapshot.shuffle,
                                repeat = snapshot.repeat,
                                isPreviousAvailable = true,
                                isNextAvailable = snapshot.hasNext,
                            ),
                        ) { event ->
                            core.playback(
                                when (event) {
                                    ControlEvent.Shuffle -> PlaybackAction.ToggleShuffle
                                    ControlEvent.Previous -> PlaybackAction.Previous
                                    ControlEvent.PlayPause -> PlaybackAction.Toggle
                                    ControlEvent.Next -> PlaybackAction.Next
                                    ControlEvent.Repeat -> PlaybackAction.CycleRepeat
                                },
                            )
                        }
                        Row(
                            Modifier.height(32.dp).fillMaxWidth().padding(horizontal = 20.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                SmallIcon(SimpIcons.Info, "Informazioni sul brano") { menu() }
                                if (video?.hasClip == true) {
                                    SmallIcon(
                                        if (clipOn) SimpIcons.MovieOff else SimpIcons.Movie,
                                        if (clipOn) "Mostra la copertina" else "Mostra il video",
                                    ) { onClipOn(!clipOn) }
                                    SmallIcon(SimpIcons.Fullscreen, "Video a schermo intero") { fullVideo = true }
                                }
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                SmallIcon(SimpIcons.PlaylistAdd, "Aggiungi a una playlist") { menu() }
                                SmallIcon(SimpIcons.QueueMusic, "Coda") { showQueue = true }
                            }
                        }
                    }
                }
            }
            LyricsCard(lyrics, cursor, startColor, core, onExpand = { fullLyrics = true })
            Spacer(Modifier.navigationBarsPadding().height(16.dp))
        }
    }
    if (fullLyrics) FullscreenLyrics(playback, core, lyrics, cursor, startColor) { fullLyrics = false }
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

/**
 * The artwork pager: one page per queue entry, the current one in the middle. A swipe that settles on
 * another page plays it (a neighbour is Next / Previous); a track change from elsewhere scrolls the
 * pager there. Repeat-one locks it, as in the reference design.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ArtworkPager(
    playback: Playback,
    core: PsytifyCore,
    height: Dp,
    topSpace: Dp,
    middlePadding: Dp,
    clip: (@Composable (Dp) -> Unit)?,
    spotColor: Color,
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
        modifier = Modifier.height(height).fillMaxWidth(),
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
        Column(Modifier.fillMaxSize()) {
            Spacer(Modifier.height(topSpace))
            Spacer(Modifier.animateContentSize().height(middlePadding).fillMaxWidth())
            BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 20.dp).aspectRatio(1f), contentAlignment = Alignment.Center) {
                if (isCurrent && clip != null) {
                    clip(maxWidth)
                } else {
                    Box(
                        Modifier.shadow(3.dp, ArtworkShape, spotColor = spotColor.copy(alpha = 0.6f), ambientColor = Color.Transparent),
                        contentAlignment = Alignment.Center,
                    ) {
                        Artwork(url, Modifier.padding(3.dp).fillMaxWidth().aspectRatio(1f), large = isCurrent)
                    }
                }
            }
        }
    }
}

/** Title (marquee), the artist (opens the artist) and the heart. */
@Composable
private fun TrackInfoRow(title: String, artist: String, liked: Boolean, onLike: () -> Unit, onArtist: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp).semantics(mergeDescendants = false) { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                color = Color.White,
                modifier = Modifier.fillMaxWidth().wrapContentHeight(align = Alignment.CenterVertically).titleMarquee(),
            )
            Spacer(Modifier.height(3.dp))
            Text(
                artist,
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 1,
                modifier = Modifier.fillMaxWidth().titleMarquee().clickable(onClickLabel = "Altro sul brano", onClick = onArtist),
            )
        }
        Spacer(Modifier.size(16.dp))
        HeartCheckBox(checked = liked, size = 32, onStateChange = onLike)
    }
}

/** The seek slider over its loading line, and the two times under it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun PlaybackControls(playback: Playback, core: PsytifyCore) {
    val snapshot = playback.snapshot
    val duration = snapshot.track?.durationMs?.toLong() ?: 0L
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(playback, snapshot.running) {
        now = SystemClock.elapsedRealtime()
        while (snapshot.running) {
            delay(TICK_MS)
            now = SystemClock.elapsedRealtime()
        }
    }
    var scrub by remember { mutableStateOf<Float?>(null) }
    val position = scrub?.let { (it * duration).toLong() } ?: playback.positionMs(now)
    val fraction = if (duration > 0) (position.toFloat() / duration).coerceIn(0f, 1f) else 0f
    val trackColor = Color.White
    Box(Modifier.padding(top = 15.dp).padding(horizontal = 20.dp)) {
        Box(Modifier.fillMaxWidth().height(24.dp), contentAlignment = Alignment.Center) {
            if (snapshot.state is PlayerState.Loading) {
                CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified) {
                    LinearProgressIndicator(
                        modifier = Modifier.fillMaxWidth().height(4.dp).padding(horizontal = 3.dp).clip(RoundedCornerShape(8.dp)),
                        color = Color.Gray,
                        trackColor = Color.DarkGray,
                        strokeCap = StrokeCap.Round,
                    )
                }
            } else {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(4.dp)
                        .padding(horizontal = 3.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(Color.Gray.copy(alpha = 0.6f)),
                )
            }
        }
        CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified) {
            val colors = SliderDefaults.colors(
                thumbColor = trackColor,
                activeTrackColor = trackColor,
                inactiveTrackColor = Color.Transparent,
            )
            val interaction = remember { MutableInteractionSource() }
            Slider(
                value = fraction,
                onValueChange = { scrub = it },
                onValueChangeFinished = {
                    scrub?.let { target ->
                        if (duration > 0) core.playback(PlaybackAction.SeekTo((target * duration).toLong().toULong()))
                    }
                    scrub = null
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 3.dp)
                    .align(Alignment.TopCenter)
                    .semantics { contentDescription = "Posizione, ${formatClock(position.toULong())} di ${formatClock(duration.toULong())}" },
                interactionSource = interaction,
                colors = colors,
                track = { state ->
                    SliderDefaults.Track(
                        sliderState = state,
                        modifier = Modifier.height(5.dp),
                        colors = colors,
                        drawStopIndicator = null,
                        thumbTrackGapSize = 0.dp,
                    )
                },
                thumb = {
                    SliderDefaults.Thumb(
                        interactionSource = interaction,
                        modifier = Modifier.height(18.dp).width(8.dp).padding(vertical = 4.dp),
                        colors = colors,
                        thumbSize = DpSize(8.dp, 8.dp),
                    )
                },
            )
        }
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp).clearAndSetSemantics {}) {
        Text(formatClock(position.toULong()), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f), textAlign = TextAlign.Left)
        Text(formatClock(duration.toULong()), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f), textAlign = TextAlign.Right)
    }
}

@Composable
private fun SmallIcon(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.size(24.dp).aspectRatio(1f).clip(CircleShape)) {
        Icon(icon, contentDescription = label, tint = Color.White)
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

/** The reference design's lyrics card under the controls, on the palette colour. */
@Composable
private fun LyricsCard(lyrics: LyricsSnapshot?, cursor: LyricsCursor, color: Color, core: PsytifyCore, onExpand: () -> Unit) {
    ElevatedCard(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 15.dp, vertical = 15.dp),
        shape = RoundedCornerShape(8.dp),
        colors = CardDefaults.elevatedCardColors(containerColor = color),
    ) {
        Column(Modifier.padding(15.dp)) {
            Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Testo", style = MaterialTheme.typography.labelMedium, color = Color.White, modifier = Modifier.weight(1f))
                SmallIcon(SimpIcons.Fullscreen, "Testo a schermo intero", onExpand)
            }
            Box(Modifier.fillMaxWidth().height(300.dp)) {
                when (val status = lyrics?.status) {
                    null, LyricsStatus.Loading -> LyricsNote("Carico il testo…")
                    LyricsStatus.NoTrack -> LyricsNote("Scegli un brano per leggere il testo.")
                    LyricsStatus.Missing -> LyricsNote("Nessun testo per questo brano.")
                    is LyricsStatus.Failed -> LyricsNote(status.message)
                    is LyricsStatus.Plain -> Text(
                        status.text,
                        style = MaterialTheme.typography.bodyLarge,
                        color = Color.White,
                        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
                    )
                    is LyricsStatus.Synced -> SyncedLines(lyrics.version, status.lines, cursor, core)
                }
            }
            if (lyrics?.status is LyricsStatus.Synced) {
                Text("Testo sincronizzato", style = MaterialTheme.typography.bodySmall, color = Color.White.copy(alpha = 0.7f), modifier = Modifier.padding(top = 10.dp))
            }
        }
    }
}

@Composable
internal fun LyricsNote(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = Color.White.copy(alpha = 0.7f))
}

@Composable
private fun SyncedLines(version: ULong, lines: List<LyricLine>, cursor: LyricsCursor, core: PsytifyCore) {
    val list = rememberLazyListState()
    val current = cursor.line?.toInt()
    val still = LocalReduceMotion.current
    LaunchedEffect(current) {
        val target = (current ?: 0).coerceAtLeast(0)
        if (still) list.scrollToItem(target) else list.animateScrollToItem(target)
    }
    LazyColumn(Modifier.fillMaxSize(), state = list) {
        itemsIndexed(lines, key = { index, _ -> index }) { index, line ->
            val active = index == current
            Text(
                if (line.pause) "…" else line.text,
                style = MaterialTheme.typography.headlineMedium,
                color = if (active) Color.White else Color.White.copy(alpha = 0.5f),
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(onClickLabel = "Vai a questo verso") { core.lyricsSeek(version, index.toUInt()) }
                    .padding(vertical = 4.dp),
            )
        }
    }
}

/** The queue in a sheet over Now Playing (its rows are part 2's to restyle). */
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
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
        )
        QueueList(core, queueVersion, playing = playing, onMenu = onMenu, modifier = Modifier.fillMaxWidth().height(480.dp))
    }
}
