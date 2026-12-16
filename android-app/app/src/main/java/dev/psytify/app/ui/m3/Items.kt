// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/AdapterItems.kt (HomeSectionHeader,
// SectionHeaderButton, HomeItemContentPlaylist, QuickPicksItem),
// ui/component/FullWidthItems.kt (SongFullWidthItems, PlaylistFullWidthItems, ArtistFullWidthItems),
// ui/component/ModalBottomSheet.kt (HeartCheckBox), ui/component/RippleIconButton.kt and
// ui/component/PlayerControlLayout.kt.
// Changes: rows take Psytify's page rows (`Row.Track`, `Row.Item`) and plain lambdas instead of YouTube
// models and Koin repositories; the download mark comes from the core; no multi-selection, explicit or
// live badges, hover zoom or desktop mouse drag; the heart burst is left out.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.ArtworkShape
import dev.psytify.app.design.LocalForceDarkText
import dev.psytify.app.design.PsytifyM3Colors
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyPalette
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.Art
import dev.psytify.app.rust.DownloadMark
import dev.psytify.app.rust.RepeatMode
import dev.psytify.app.rust.RowState
import dev.psytify.app.ui.icon.DownloadForOffline
import dev.psytify.app.ui.icon.Downloading
import dev.psytify.app.ui.icon.Error
import dev.psytify.app.ui.icon.Favorite
import dev.psytify.app.ui.icon.FavoriteBorder
import dev.psytify.app.ui.icon.History
import dev.psytify.app.ui.icon.PushPin
import dev.psytify.app.ui.icon.MoreVert
import dev.psytify.app.ui.icon.Pause
import dev.psytify.app.ui.icon.PlayArrow
import dev.psytify.app.ui.icon.QueueMusic
import dev.psytify.app.ui.icon.Repeat
import dev.psytify.app.ui.icon.RepeatOne
import dev.psytify.app.ui.icon.Shuffle
import dev.psytify.app.ui.icon.SimpIcons
import dev.psytify.app.ui.icon.SkipNextOutline
import dev.psytify.app.ui.icon.SkipPreviousOutline
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import dev.psytify.app.rust.Row as PageRow

/** Android packs the Home cards tighter than desktop: 8dp sides. */
private val cardSidePadding = 8.dp

/** A shelf's header: the strapline (if any) over the title, and its one button. */
@Composable
fun HomeSectionHeader(
    title: String,
    subtitle: String? = null,
    button: String? = null,
    onButton: () -> Unit = {},
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            if (!subtitle.isNullOrEmpty()) Text(text = subtitle, style = MaterialTheme.typography.bodySmall)
            Text(
                text = title,
                style = MaterialTheme.typography.headlineMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (button != null) SectionHeaderButton(text = button, onClick = onButton)
    }
}

/** «Mostra tutto» / «Riproduci tutto» beside a section title, no taller than the title. */
@Composable
fun SectionHeaderButton(text: String, onClick: () -> Unit) {
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified) {
        TextButton(
            onClick = onClick,
            modifier = Modifier.defaultMinSize(minHeight = 1.dp),
            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 2.dp),
            colors = ButtonDefaults.textButtonColors().copy(contentColor = MaterialTheme.colorScheme.onSurface),
        ) {
            Text(text, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** A cover card of a Home shelf: the square artwork, the title on two lines, the subtitle. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun HomeItemContentPlaylist(
    title: String,
    subtitle: String,
    coverUrl: String?,
    onClick: () -> Unit,
    thumbSize: Dp = 160.dp,
    round: Boolean = false,
    onLongClick: (() -> Unit)? = null,
) {
    val forceDark = LocalForceDarkText.current
    val titleColor = if (forceDark) Color.White else MaterialTheme.colorScheme.onSurface
    Box(
        Modifier
            .wrapContentSize()
            .clip(RoundedCornerShape(8.dp))
            .combinedClickable(onClick = onClick, onLongClick = onLongClick),
    ) {
        Column(
            Modifier
                .padding(start = cardSidePadding, top = 10.dp, end = cardSidePadding, bottom = 6.dp)
                .heightIn(min = thumbSize + 66.dp),
        ) {
            Artwork(
                coverUrl,
                Modifier.size(thumbSize).aspectRatio(1f),
                shape = if (round) CircleShape else ArtworkShape,
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                color = titleColor,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.width(thumbSize).wrapContentHeight(align = Alignment.CenterVertically).padding(top = 8.dp),
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                modifier = Modifier.width(thumbSize).wrapContentHeight(align = Alignment.CenterVertically).titleMarquee(),
            )
        }
    }
}

/** A row of Quick picks: 44dp artwork, title and artist, in a 56dp cell of the four-row grid. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun QuickPicksItem(
    title: String,
    artist: String,
    coverUrl: String?,
    width: Dp,
    playing: Boolean,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    Box(
        Modifier
            .wrapContentHeight()
            .width(width - 30.dp)
            .clip(RoundedCornerShape(8.dp))
            .combinedClickable(onClick = onClick, onLongClick = onLongClick),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 6.dp)) {
            Box(Modifier.align(Alignment.CenterVertically).size(44.dp)) {
                Artwork(coverUrl, Modifier.fillMaxSize())
                if (playing) {
                    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.5f), ArtworkShape)) {
                        AudioPlayingIndicator(Modifier.fillMaxSize())
                    }
                }
            }
            Column(
                Modifier.padding(start = 16.dp).align(Alignment.CenterVertically),
                verticalArrangement = Arrangement.SpaceEvenly,
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.fillMaxWidth().padding(bottom = 3.dp).titleMarquee(initialDelayMillis = 2000, repeatDelayMillis = 2000),
                )
                Text(
                    text = artist,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

/** TalkBack's word for a row's state after its text. */
private fun RowState.spoken(): String? = when (this) {
    RowState.PLAYING -> "in riproduzione"
    RowState.PAUSED -> "in pausa"
    RowState.BUSY -> "apro…"
    RowState.IDLE -> null
}

/**
 * A song row (the reference design's `SongFullWidthItems`): 48dp artwork (or the track number, or the playing
 * bars), title and artist, the download mark before the artist, the ⋯ button. A swipe to the right
 * reveals the queue icon and, pulled all the way, adds the track to the queue.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SongFullWidthItems(
    row: PageRow.Track,
    onClick: () -> Unit,
    onMore: (() -> Unit)?,
    onAddToQueue: (() -> Unit)?,
    modifier: Modifier = Modifier,
    highlight: Boolean = false,
) {
    val forceDark = LocalForceDarkText.current
    val contentColor = if (forceDark) PsytifyPalette.TEXT_PRIMARY else MaterialTheme.colorScheme.onSurface
    val subtitleColor = if (forceDark) PsytifyPalette.TEXT_SECONDARY else MaterialTheme.colorScheme.onSurfaceVariant
    val maxOffset = 360f
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val offsetX = remember { Animatable(0f) }
    var heightDp by remember { mutableStateOf(0.dp) }
    val current = row.state == RowState.PLAYING || row.state == RowState.PAUSED
    val busy = row.state == RowState.BUSY
    Box(modifier) {
        Crossfade(offsetX.value >= maxOffset / 2, label = "queue") { reveal ->
            if (reveal) {
                Box(
                    Modifier.height(heightDp).aspectRatio(1f).padding(start = PhoneGutter).align(Alignment.CenterStart),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(SimpIcons.QueueMusic, contentDescription = null, tint = contentColor)
                }
            }
        }
        Box(
            Modifier
                .offset { IntOffset(offsetX.value.roundToInt(), 0) }
                .padding(horizontal = PsytifyLayout.S3)
                .clip(MoonShapes.Tile)
                .background(
                    when {
                        current -> contentColor.copy(alpha = 0.06f)
                        highlight -> MaterialTheme.colorScheme.surfaceContainerHigh
                        else -> Color.Transparent
                    },
                )
                .combinedClickable(
                    enabled = !busy,
                    onClick = onClick,
                    onLongClickLabel = onMore?.let { "Altro" },
                    onLongClick = onMore,
                )
                .semantics {
                    row.state.spoken()?.let { stateDescription = it }
                    if (onAddToQueue != null) {
                        customActions = listOf(CustomAccessibilityAction("Aggiungi alla coda") { onAddToQueue(); true })
                    }
                }
                .pointerInput(onAddToQueue) {
                    if (onAddToQueue != null) {
                        detectHorizontalDragGestures(
                            onHorizontalDrag = { change, dragAmount ->
                                if (offsetX.value + dragAmount > 0) {
                                    change.consume()
                                    scope.launch { offsetX.snapTo((offsetX.value + dragAmount).coerceAtMost(maxOffset)) }
                                }
                            },
                            onDragEnd = {
                                if (offsetX.value == maxOffset) onAddToQueue()
                                scope.launch { offsetX.animateTo(0f) }
                            },
                        )
                    }
                }
                .onGloballyPositioned { heightDp = with(density) { it.size.height.toDp() } },
        ) {
            Row(
                Modifier.padding(vertical = PsytifyLayout.S1 + 2.dp, horizontal = PsytifyLayout.S3).fillMaxWidth().alpha(if (busy) 0.6f else 1f),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(if (row.art == null && row.number != null) PsytifyLayout.S6 else 52.dp), contentAlignment = Alignment.CenterStart) {
                    Crossfade(row.state == RowState.PLAYING, label = "playing") { playing ->
                        val number = row.number
                        when {
                            playing -> AudioPlayingIndicator(Modifier.fillMaxSize())
                            row.art != null -> ArtThumb(row.art, Modifier.fillMaxSize())
                            number != null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.CenterStart) {
                                Text(number.toString().padStart(2, '0'), color = subtitleColor, style = PsytifyText.NUMERIC)
                            }
                            else -> Holder(Modifier.fillMaxSize().clip(ArtworkShape))
                        }
                    }
                }
                Column(
                    Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2).align(Alignment.CenterVertically),
                    verticalArrangement = Arrangement.SpaceEvenly,
                ) {
                    Text(
                        text = row.title,
                        style = PsytifyText.TRACK_TITLE,
                        maxLines = 1,
                        color = contentColor,
                        modifier = Modifier.fillMaxWidth().wrapContentHeight(align = Alignment.CenterVertically).titleMarquee(),
                    )
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        DownloadMarkIcon(row.download, contentColor)
                        Text(
                            text = if (busy) "Apro… · ${row.subtitle}" else row.subtitle,
                            style = PsytifyText.SECONDARY_BODY,
                            maxLines = 1,
                            color = subtitleColor,
                            modifier = Modifier.fillMaxWidth().wrapContentHeight(align = Alignment.CenterVertically).titleMarquee(),
                        )
                    }
                }
                if (row.duration.isNotEmpty() && !busy) {
                    Text(row.duration, style = PsytifyText.NUMERIC, color = subtitleColor, maxLines = 1)
                }
                if (busy) {
                    CircularProgressIndicator(Modifier.size(18.dp), color = contentColor, strokeWidth = 2.dp)
                } else if (onMore != null) {
                    RippleIconButton(SimpIcons.MoreVert, contentDescription = "Altro", tint = contentColor, onClick = onMore)
                }
            }
        }
    }
}

/** Where a track is in the downloads, before its artist (the reference design shows only the downloaded mark). */
@Composable
private fun DownloadMarkIcon(mark: DownloadMark, tint: Color) {
    val (icon, color, label) = when (mark) {
        DownloadMark.NONE -> return
        DownloadMark.SAVED -> Triple(SimpIcons.DownloadForOffline, tint, "Scaricato")
        DownloadMark.DOWNLOADING -> Triple(null, tint, "In download")
        DownloadMark.QUEUED -> Triple(SimpIcons.Downloading, tint.copy(alpha = 0.6f), "In coda")
        DownloadMark.LOST -> Triple(SimpIcons.Error, MaterialTheme.colorScheme.error, "File mancante")
        DownloadMark.FAILED -> Triple(SimpIcons.Error, MaterialTheme.colorScheme.error, "Download non riuscito")
    }
    Row(Modifier.semantics { contentDescription = label }) {
        if (icon == null) {
            DownloadingIndicator(Modifier.size(16.dp), color = color)
        } else {
            Icon(icon, tint = color, contentDescription = null, modifier = Modifier.size(16.dp).padding(2.dp))
        }
        Spacer(Modifier.width(4.dp))
    }
}

/** A row's picture: the cover, the round portrait, or the drawn tile of a pinned entry. */
@Composable
fun ArtThumb(art: Art, modifier: Modifier) {
    when (art) {
        is Art.Cover -> Artwork(art.url, modifier)
        is Art.Round -> Artwork(art.url, modifier, shape = CircleShape)
        is Art.Liked -> PinnedTile(SimpIcons.Favorite, MaterialTheme.colorScheme.onSurface, modifier)
        is Art.Downloads -> PinnedTile(SimpIcons.DownloadForOffline, MaterialTheme.colorScheme.primary, modifier)
        is Art.Search -> PinnedTile(SimpIcons.History, MaterialTheme.colorScheme.onSurfaceVariant, modifier)
    }
}

/** A tinted icon on a tonal tile (the pinned Favourite / Downloaded entries of the library). */
@Composable
fun PinnedTile(icon: ImageVector, tint: Color, modifier: Modifier) {
    Box(
        modifier.clip(ArtworkShape).background(MaterialTheme.colorScheme.surfaceContainerHighest),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.fillMaxSize(0.5f))
    }
}

/** An album, playlist or pinned entry (the reference design's `PlaylistFullWidthItems`): 48dp art, title, «Tipo • detail». */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PlaylistFullWidthItems(
    title: String,
    detail: String,
    art: Art,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    pinned: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    rightView: (@Composable () -> Unit)? = null,
) {
    val forceDark = LocalForceDarkText.current
    val contentColor = if (forceDark) PsytifyPalette.TEXT_PRIMARY else MaterialTheme.colorScheme.onSurface
    val subtitleColor = if (forceDark) PsytifyPalette.TEXT_SECONDARY else MaterialTheme.colorScheme.onSurfaceVariant
    Box(
        modifier
            .padding(horizontal = PsytifyLayout.S3)
            .clip(MoonShapes.Tile)
            .combinedClickable(
                onClick = onClick,
                onLongClickLabel = onLongClick?.let { "Altro" },
                onLongClick = onLongClick,
            ),
    ) {
        Row(
            Modifier.padding(vertical = PsytifyLayout.S1 + 2.dp, horizontal = PsytifyLayout.S3).fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ArtThumb(art, Modifier.size(52.dp))
            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2).align(Alignment.CenterVertically)) {
                Text(
                    text = title,
                    style = PsytifyText.TRACK_TITLE,
                    maxLines = 1,
                    color = contentColor,
                    modifier = Modifier.fillMaxWidth().titleMarquee(),
                )
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (pinned) {
                        Image(
                            imageVector = SimpIcons.PushPin,
                            contentDescription = null,
                            colorFilter = ColorFilter.tint(MaterialTheme.colorScheme.primary),
                            modifier = Modifier.size(16.dp).rotate(30f),
                        )
                    }
                    Text(
                        text = detail,
                        style = PsytifyText.SECONDARY_BODY,
                        maxLines = 1,
                        color = subtitleColor,
                        modifier = Modifier.fillMaxWidth().titleMarquee(),
                    )
                }
            }
            rightView?.invoke()
        }
    }
}

/** An artist (the reference design's `ArtistFullWidthItems`): the round portrait, the name, «Artista». */
@Composable
fun ArtistFullWidthItems(
    name: String,
    detail: String,
    art: Art,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val forceDark = LocalForceDarkText.current
    val contentColor = if (forceDark) PsytifyPalette.TEXT_PRIMARY else MaterialTheme.colorScheme.onSurface
    val subtitleColor = if (forceDark) PsytifyPalette.TEXT_SECONDARY else MaterialTheme.colorScheme.onSurfaceVariant
    Box(modifier.padding(horizontal = PsytifyLayout.S3).clip(MoonShapes.Tile).clickable(onClick = onClick)) {
        Row(
            Modifier.padding(vertical = PsytifyLayout.S1 + 2.dp, horizontal = PsytifyLayout.S3).fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ArtThumb(art, Modifier.size(52.dp))
            Column(Modifier.weight(1f).padding(start = PsytifyLayout.S3, end = PsytifyLayout.S2).align(Alignment.CenterVertically)) {
                Text(name, style = PsytifyText.TRACK_TITLE, maxLines = 1, color = contentColor, modifier = Modifier.fillMaxWidth().titleMarquee())
                Text(detail, style = PsytifyText.SECONDARY_BODY, maxLines = 1, color = subtitleColor, modifier = Modifier.fillMaxWidth())
            }
        }
    }
}

/** An icon button with a plain glyph (the reference design's `RippleIconButton`). */
@Composable
fun RippleIconButton(
    imageVector: ImageVector,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    tint: Color = Color.White,
    onClick: () -> Unit,
) {
    IconButton(onClick = onClick, modifier = modifier) {
        Icon(imageVector, contentDescription, tint = tint)
    }
}

@Composable
fun PlayPauseButton(isPlaying: Boolean, modifier: Modifier = Modifier, tint: Color = Color.White, onClick: () -> Unit) {
    RippleIconButton(
        if (!isPlaying) SimpIcons.PlayArrow else SimpIcons.Pause,
        contentDescription = if (isPlaying) "Pausa" else "Riproduci",
        modifier = modifier,
        tint = tint,
        onClick = onClick,
    )
}

/** The heart: the outline in [tint], or the filled heart in the same colour (never a pink). */
@Composable
fun HeartCheckBox(size: Int = 24, checked: Boolean, tint: Color = Color.White, onStateChange: (() -> Unit)? = null) {
    Box(
        Modifier
            .size(size.dp)
            .clip(CircleShape)
            .clickable(onClickLabel = if (checked) "Togli da Brani che ti piacciono" else "Aggiungi a Brani che ti piacciono") {
                onStateChange?.invoke()
            }
            .semantics { stateDescription = if (checked) "Ti piace" else "Non ti piace" },
    ) {
        Crossfade(targetState = checked, modifier = Modifier.fillMaxSize(), label = "heart") {
            if (it) {
                Image(
                    imageVector = SimpIcons.Favorite,
                    contentDescription = null,
                    colorFilter = ColorFilter.tint(tint),
                    modifier = Modifier.fillMaxSize().padding(4.dp),
                )
            } else {
                Image(
                    imageVector = SimpIcons.FavoriteBorder,
                    contentDescription = null,
                    modifier = Modifier.fillMaxSize().padding(4.dp),
                    colorFilter = ColorFilter.tint(tint),
                )
            }
        }
    }
}

/** What the transport row can do right now. */
data class ControlState(
    val isPlaying: Boolean,
    val isShuffle: Boolean,
    val repeat: RepeatMode,
    val isPreviousAvailable: Boolean,
    val isNextAvailable: Boolean,
)

enum class ControlEvent { Shuffle, Previous, PlayPause, Next, Repeat }

/**
 * Shuffle, previous, the play pill, next, repeat (D-020): previous and next as light outline glyphs, the pill
 * the one filled control, every glyph one size; the active shuffle and repeat in [activeColor].
 */
@Composable
fun PlayerControlLayout(
    controllerState: ControlState,
    isSmallSize: Boolean = false,
    horizontalPadding: Dp = 20.dp,
    activeColor: Color = MaterialTheme.colorScheme.primary,
    contentColor: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    onUIEvent: (ControlEvent) -> Unit,
) {
    val height = if (isSmallSize) 48.dp else 96.dp
    val smallIcon = if (isSmallSize) 22.dp to 48.dp else 26.dp to 48.dp
    val mediumIcon = if (isSmallSize) 22.dp to 48.dp else 26.dp to 52.dp
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceEvenly,
        modifier = Modifier.fillMaxWidth().height(height).padding(horizontal = horizontalPadding),
    ) {
        ControlCell(smallIcon, "Riproduzione casuale", if (controllerState.isShuffle) "attiva" else "disattivata", { onUIEvent(ControlEvent.Shuffle) }) {
            Crossfade(targetState = controllerState.isShuffle, label = "Shuffle Button") { on ->
                Icon(SimpIcons.Shuffle, tint = if (on) activeColor else contentColor, contentDescription = null, modifier = Modifier.size(smallIcon.first))
            }
        }
        // Previous and next are the light outline glyphs, the play pill the one filled control (D-020).
        val light = MaterialTheme.colorScheme.onSurfaceVariant
        ControlCell(mediumIcon, "Precedente", null, {
            if (controllerState.isPreviousAvailable) onUIEvent(ControlEvent.Previous)
        }) {
            Icon(
                SimpIcons.SkipPreviousOutline,
                tint = if (controllerState.isPreviousAvailable) light else light.copy(alpha = 0.4f),
                contentDescription = null,
                modifier = Modifier.size(mediumIcon.first),
            )
        }
        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
            PlayPill(
                playing = controllerState.isPlaying,
                loading = false,
                container = MaterialTheme.colorScheme.surfaceContainerHighest,
                onClick = { onUIEvent(ControlEvent.PlayPause) },
                size = if (isSmallSize) PlayPillSmall else PlayPillLarge,
                iconSize = if (isSmallSize) 22.dp else 28.dp,
            )
        }
        ControlCell(mediumIcon, "Successivo", null, {
            if (controllerState.isNextAvailable) onUIEvent(ControlEvent.Next)
        }) {
            Icon(
                SimpIcons.SkipNextOutline,
                tint = if (controllerState.isNextAvailable) light else light.copy(alpha = 0.4f),
                contentDescription = null,
                modifier = Modifier.size(mediumIcon.first),
            )
        }
        val repeatState = when (controllerState.repeat) {
            RepeatMode.OFF -> "disattivato"
            RepeatMode.ALL -> "tutta la coda"
            RepeatMode.ONE -> "questo brano"
        }
        ControlCell(smallIcon, "Ripeti", repeatState, { onUIEvent(ControlEvent.Repeat) }) {
            Crossfade(targetState = controllerState.repeat, label = "repeat") { rs ->
                Icon(
                    if (rs == RepeatMode.ONE) SimpIcons.RepeatOne else SimpIcons.Repeat,
                    tint = if (rs == RepeatMode.OFF) contentColor else activeColor,
                    contentDescription = null,
                    modifier = Modifier.size(smallIcon.first),
                )
            }
        }
    }
}

@Composable
private fun androidx.compose.foundation.layout.RowScope.ControlCell(
    size: Pair<Dp, Dp>,
    label: String,
    state: String?,
    onClick: () -> Unit,
    content: @Composable () -> Unit,
) {
    Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
        Box(
            Modifier
                .size(size.second)
                .aspectRatio(1f)
                .clip(CircleShape)
                .clickable(onClick = onClick)
                .semantics {
                    contentDescription = label
                    if (state != null) stateDescription = state
                },
            contentAlignment = Alignment.Center,
        ) { content() }
    }
}

/**
 * How much of the bottom of a tab's screen is covered, as the shell measured it last: the mini player, the bar and
 * the system's gesture area under it, and the card of a core that did not restart. Not the bar's fade (the page
 * dissolves into it and a tap there reaches the page) nor a passing notice. Zero where no shell is around (a screen
 * drawn alone). A screen whose last control must be reachable keeps at least this much room under it.
 */
val LocalBottomOverlay = compositionLocalOf { 0.dp }

/**
 * Space for the floating bottom bar and mini player under a scrolling page, plus the system navigation
 * inset: the bar already pads itself for the inset, so the content must clear both. Never less than what the
 * shell measured ([LocalBottomOverlay]): with the core's problem card up, the overlay is taller.
 */
val BottomBarClearance: Dp
    @Composable get() = maxOf(150.dp + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding(), LocalBottomOverlay.current)

@Composable
fun FillerHeight(height: Dp) = Spacer(Modifier.fillMaxWidth().height(height))
