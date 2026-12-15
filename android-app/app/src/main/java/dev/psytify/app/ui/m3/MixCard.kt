// The Home's «Creati per te» card for a personal mix (D-037), after the desktop's `components/mix_card.rs`, on the
// phone's terms: a square of artwork with `TILE` corners that shows the mix's lead picture full bleed (the core
// picks it: the lead artist's portrait, else the first cover) and, over its bottom, an editorial band on a scrim of
// the page colour: the number and kind in Geist Mono («01 · DAILY MIX», from the tile's `badge`) over the mix name
// in Geist Sans. The Psytify mark sits at the top left under a lighter scrim. A mix with no picture is a
// typographic card (the name on `surface-container-high`), never a grid of notes. Under the card, the artists.
// Artwork colour stays inside the square; the band and the mark use the scheme's roles only, never literals.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyShape
import dev.psytify.app.design.PsytifyText
import dev.psytify.app.rust.Shelf
import dev.psytify.app.rust.Tile
import dev.psytify.app.ui.icon.PsytifyMark
import dev.psytify.app.ui.icon.SimpIcons

/** From this side the name takes the page-title step, as on the desktop card. */
private val BoldSide = 180.dp

/** The card's side on the narrowest and the widest phones; between them two cards and a peek of the third fit. */
private val MixSideMin = 140.dp
private val MixSideMax = 176.dp

/** What shows of the next card at the edge of the row: the hint that the row goes on. */
private val MixPeek = 36.dp

/**
 * The artwork of a mix: [coverUrl] full bleed (none makes the typographic card), the Psytify mark at the top
 * left and, at the bottom, the mono [kicker] over the [name]. [band] is false where the name is written next to
 * the art (the mix's page, once there is a picture), so it does not say it twice.
 */
@Composable
fun MixArt(
    kicker: String,
    name: String,
    coverUrl: String?,
    side: Dp,
    modifier: Modifier = Modifier,
    shape: Shape = MoonShapes.Tile,
    band: Boolean = true,
) {
    val colors = MaterialTheme.colorScheme
    val ground = colors.background
    Box(modifier.size(side).clip(shape).background(colors.surfaceContainerHigh)) {
        if (coverUrl != null) {
            Artwork(coverUrl, Modifier.fillMaxSize(), shape = shape)
            // The top scrim keeps the mark readable on a bright picture; the bottom one carries the band.
            Box(
                Modifier
                    .align(Alignment.TopStart)
                    .fillMaxWidth()
                    .height(side * 0.3f)
                    .background(Brush.verticalGradient(listOf(ground.copy(alpha = 0.45f), ground.copy(alpha = 0f)))),
            )
            if (band) {
                Box(
                    Modifier
                        .align(Alignment.BottomStart)
                        .fillMaxWidth()
                        .height(side * 0.66f)
                        .background(Brush.verticalGradient(listOf(ground.copy(alpha = 0f), ground.copy(alpha = 0.92f)))),
                )
            }
        }
        Icon(
            SimpIcons.PsytifyMark,
            contentDescription = null,
            tint = colors.onSurface,
            modifier = Modifier.align(Alignment.TopStart).padding(PsytifyLayout.S3).size(PsytifyLayout.ICON),
        )
        if (band || coverUrl == null) {
            Column(Modifier.align(Alignment.BottomStart).padding(PsytifyLayout.S3)) {
                if (kicker.isNotBlank()) {
                    MonoMeta(kicker, color = colors.onSurface)
                    Spacer(Modifier.height(PsytifyLayout.S1))
                }
                Text(
                    name,
                    style = if (side >= BoldSide) PsytifyText.PAGE_TITLE else PsytifyText.SECTION_TITLE,
                    color = colors.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * A card of «Creati per te»: the [MixArt] of the tile (its `badge` is the mono kicker, its `title` the name) and,
 * under it, the artists in two lines. A tap opens the mix's page.
 */
@Composable
fun MixCard(tile: Tile, side: Dp, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Column(
        modifier
            .width(side)
            // The touch area's lower corners stay small and clear of the text, so no letter is clipped.
            .clip(RoundedCornerShape(PsytifyShape.TILE, PsytifyShape.TILE, PsytifyShape.S, PsytifyShape.S))
            .clickable(onClickLabel = "Apri il mix", onClick = onClick)
            .padding(bottom = PsytifyLayout.S2)
            .semantics(mergeDescendants = true) {},
    ) {
        MixArt(kicker = tile.badge.orEmpty(), name = tile.title, coverUrl = tile.coverUrl, side = side)
        if (tile.subtitle.isNotBlank()) {
            Spacer(Modifier.height(PsytifyLayout.S2))
            Text(
                tile.subtitle,
                style = PsytifyText.SECONDARY_BODY,
                color = colors.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/**
 * The shelf of mix cards: its plain title, then one row of cards. The side follows the screen so that two
 * cards and the edge of a third are on screen, and the row settles on a card when a swipe ends, so a thumb
 * leaves it on a whole card.
 */
@Composable
fun MixShelf(shelf: Shelf, onTile: (Int) -> Unit) {
    val state = rememberLazyListState()
    val width = LocalConfiguration.current.screenWidthDp.dp
    val side = ((width - PhoneGutter - PsytifyLayout.S4 * 2 - MixPeek) / 2).coerceIn(MixSideMin, MixSideMax)
    Column(Modifier.padding(bottom = PsytifyLayout.S6)) {
        SectionTitle(shelf.title, Modifier.padding(horizontal = PhoneGutter))
        Spacer(Modifier.height(PsytifyLayout.S3))
        LazyRow(
            state = state,
            flingBehavior = rememberSnapFlingBehavior(state, SnapPosition.Start),
            contentPadding = PaddingValues(horizontal = PhoneGutter),
            horizontalArrangement = Arrangement.spacedBy(PsytifyLayout.S4),
        ) {
            itemsIndexed(shelf.tiles, key = { _, tile -> tile.key }) { index, tile ->
                MixCard(tile, side, onClick = { onTile(index) })
            }
        }
    }
}
