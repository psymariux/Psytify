// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/ChipGroup.kt (Chip, ChipBody) and
// ui/component/Shimmer.kt (HomeShimmer, QuickPicksShimmer, HomeItemShimmer, ShimmerSearchItem).
// Changes: glass through `Modifier.glass` and no loading ring around the chip; shimmer colours from the
// Psytify tokens.
package dev.psytify.app.ui.m3

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ElevatedFilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * A filter chip: no fill and an `outlineVariant` rim, or a solid `primary` fill once selected. Liquid Glass frosts
 * the unselected ones only while [glass] is on: a chip drawn inside the page the glass samples (a row of a list, the
 * Profilo tab) must pass false, or the recorded layer would have to draw itself (a RenderNode cycle that crashes the
 * app); the chips of a header outside the source ([OverPage]) keep it.
 */
@Composable
fun Chip(isSelected: Boolean, text: String, modifier: Modifier = Modifier, glass: Boolean = true, onClick: () -> Unit) {
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified) {
        ElevatedFilterChip(
            modifier = modifier.padding(1.dp).then(if (isSelected || !glass) Modifier else Modifier.glass(CircleShape, Color.Transparent, GlassLook.Frosted)),
            shape = CircleShape,
            elevation = FilterChipDefaults.elevatedFilterChipElevation(elevation = 0.dp),
            colors = FilterChipDefaults.elevatedFilterChipColors(
                containerColor = Color.Transparent,
                selectedContainerColor = MaterialTheme.colorScheme.primary,
                labelColor = MaterialTheme.colorScheme.onSurfaceVariant,
                selectedLabelColor = MaterialTheme.colorScheme.onPrimary,
            ),
            onClick = onClick,
            label = { Text(text, maxLines = 1) },
            border = FilterChipDefaults.filterChipBorder(
                enabled = true,
                selected = isSelected,
                selectedBorderColor = Color.Transparent,
                borderColor = MaterialTheme.colorScheme.outlineVariant,
            ),
            selected = isSelected,
        )
    }
}

@Composable
private fun ShimmerBox(modifier: Modifier) {
    Box(modifier.clip(RoundedCornerShape(10)).shimmer())
}

@Composable
fun HomeItemShimmer() {
    Column {
        ShimmerBox(Modifier.padding(vertical = 8.dp).width(150.dp).height(20.dp))
        Row {
            repeat(3) { PlaylistShimmer() }
        }
    }
}

@Composable
fun PlaylistShimmer() {
    Column(Modifier.height(270.dp).padding(10.dp)) {
        ShimmerBox(Modifier.size(160.dp))
        Spacer(Modifier.size(10.dp))
        ShimmerBox(Modifier.width(130.dp).height(18.dp))
        Spacer(Modifier.size(10.dp))
        ShimmerBox(Modifier.width(130.dp).height(18.dp))
    }
}

@Composable
fun QuickPicksShimmerItem() {
    Row(Modifier.height(70.dp).padding(10.dp)) {
        ShimmerBox(Modifier.size(50.dp))
        Column(
            Modifier
                .padding(start = 10.dp)
                .wrapContentHeight(align = Alignment.CenterVertically)
                .align(Alignment.CenterVertically),
        ) {
            ShimmerBox(Modifier.width(300.dp).height(21.dp))
            Spacer(Modifier.height(3.dp))
            ShimmerBox(Modifier.width(260.dp).height(21.dp))
        }
    }
}

@Composable
fun QuickPicksShimmer() {
    Column {
        ShimmerBox(Modifier.padding(vertical = 8.dp).width(150.dp).height(20.dp))
        repeat(4) { QuickPicksShimmerItem() }
    }
}

/** The whole Home while its first shelves load. */
@Composable
fun HomeShimmer() {
    Column(Modifier.padding(horizontal = 15.dp)) {
        QuickPicksShimmer()
        repeat(2) { HomeItemShimmer() }
    }
}

@Composable
fun ShimmerSearchItem() {
    Row(
        modifier = Modifier.padding(vertical = 8.dp, horizontal = 16.dp).wrapContentHeight(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(56.dp).clip(RoundedCornerShape(4.dp)).shimmer())
        Spacer(Modifier.width(12.dp))
        Column {
            Box(Modifier.width(200.dp).height(16.dp).clip(RoundedCornerShape(4.dp)).shimmer())
            Spacer(Modifier.height(8.dp))
            Box(Modifier.width(150.dp).height(14.dp).clip(RoundedCornerShape(4.dp)).shimmer())
            Spacer(Modifier.height(8.dp))
            Box(Modifier.width(80.dp).height(12.dp).clip(RoundedCornerShape(4.dp)).shimmer())
        }
    }
}

/** A small round surface, as the flat mini player puts behind its controls. */
@Composable
fun CircleSurface(size: Dp, color: Color, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(modifier.size(size).background(color, CircleShape), contentAlignment = Alignment.Center) { content() }
}
