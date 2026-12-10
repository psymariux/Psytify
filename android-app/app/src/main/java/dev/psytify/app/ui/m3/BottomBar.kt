package dev.psytify.app.ui.m3

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.design.PsytifyTiming
import dev.psytify.app.ui.icon.Home
import dev.psytify.app.ui.icon.LibraryMusic
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.Search
import dev.psytify.app.ui.icon.SimpIcons

/** The bar's height open (icon and label) and folded (icon only): both keep 48 dp targets. */
private val BarOpen = 60.dp
private val BarFolded = 48.dp

/** The mini player's card: its height and how far it stays from the screen's edges. */
internal val MiniPlayerHeight = 64.dp
private val MiniPlayerInset = PsytifyLayout.S3

/** The bar's places, in the order the bar shows them. */
enum class BarTab(val label: String, val icon: ImageVector) {
    HOME("Home", SimpIcons.Home),
    LIBRARY("Libreria", SimpIcons.LibraryMusic),
    PROFILE("Profilo", SimpIcons.Person),
    SEARCH("Cerca", SimpIcons.Search),
}

private val BarOrder = listOf(BarTab.HOME, BarTab.SEARCH, BarTab.LIBRARY, BarTab.PROFILE)

/**
 * The phone's bottom bar (D-017): a light row of icon and label on the page's own black, fading up into the
 * content, no capsule and no slab. Above it the mini player floats as an inset card (D-020). Folded ([expanded] false:
 * the page scrolls down, or Search is open) the labels go and the row shrinks to its 48 dp targets; a tap on a
 * tab opens it again ([onExpand]).
 */
@Composable
fun FoldingBottomBar(
    selected: BarTab,
    expanded: Boolean,
    onExpand: () -> Unit,
    onSelect: (BarTab) -> Unit,
    modifier: Modifier = Modifier,
    miniPlayer: (@Composable (Modifier) -> Unit)? = null,
) {
    val still = LocalReduceMotion.current
    val unfold by animateFloatAsState(
        if (expanded) 1f else 0f,
        animationSpec = if (still) snap() else tween(PsytifyTiming.PANEL_MS),
        label = "barFold",
    )
    val height by animateDpAsState(
        if (expanded) BarOpen else BarFolded,
        animationSpec = if (still) snap() else tween(PsytifyTiming.PANEL_MS),
        label = "barHeight",
    )
    val page = MaterialTheme.colorScheme.background
    Column(modifier.fillMaxWidth()) {
        // The page fades into the bar's black above it: no edge, no slab.
        Spacer(
            Modifier
                .fillMaxWidth()
                .height(PsytifyLayout.S6)
                .background(Brush.verticalGradient(0f to page.copy(alpha = 0f), 1f to page.copy(alpha = 0.94f))),
        )
        Column(
            Modifier
                .fillMaxWidth()
                .background(Brush.verticalGradient(0f to page.copy(alpha = 0.94f), 0.3f to page))
                .padding(WindowInsets.navigationBars.asPaddingValues()),
        ) {
            if (miniPlayer != null) {
                miniPlayer(
                    Modifier
                        .padding(horizontal = MiniPlayerInset)
                        .fillMaxWidth()
                        .height(MiniPlayerHeight),
                )
                Spacer(Modifier.height(PsytifyLayout.S1))
            }
            BarRow(height, unfold, selected, expanded, onExpand, onSelect)
        }
    }
}

@Composable
private fun BarRow(height: Dp, unfold: Float, selected: BarTab, expanded: Boolean, onExpand: () -> Unit, onSelect: (BarTab) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .height(height)
            .padding(horizontal = PsytifyLayout.S2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BarOrder.forEach { tab ->
            NavTab(
                tab = tab,
                on = tab == selected,
                labels = unfold,
                onClick = {
                    if (!expanded) onExpand()
                    onSelect(tab)
                },
                modifier = Modifier.weight(1f).fillMaxHeight(),
            )
        }
    }
}

/** The crescent under the chosen place (D-020). */
private val CrescentSide = 9.dp

/**
 * One place of the bar (D-020): the icon, the label under it (faded by [labels] while the bar folds) and, under
 * the chosen place only, a small crescent in the accent (selection is what the accent is for). No pill and no
 * fill: the chosen tab is told by the crescent, the label's weight and its colour together.
 */
@Composable
private fun NavTab(tab: BarTab, on: Boolean, labels: Float, onClick: () -> Unit, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    val tint = if (on) colors.onSurface else colors.onSurfaceVariant
    Column(
        modifier
            .clip(MoonShapes.Tile)
            .clickable(role = Role.Tab, onClickLabel = tab.label, onClick = onClick)
            .semantics(mergeDescendants = true) {
                // The name stays when the bar folds and the label is hidden (TalkBack names every tab).
                if (labels <= 0.02f) contentDescription = tab.label
                this.selected = on
            },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(tab.icon, contentDescription = null, tint = tint, modifier = Modifier.size(PsytifyLayout.S5))
        if (labels > 0.02f) {
            Spacer(Modifier.height(2.dp * labels))
            Text(
                tab.label,
                style = MaterialTheme.typography.bodySmall.copy(
                    fontSize = 12.sp,
                    fontWeight = if (on) FontWeight.Medium else FontWeight.Normal,
                ),
                color = tint,
                maxLines = 1,
                modifier = Modifier.alpha(labels),
            )
        }
        Spacer(Modifier.height(2.dp))
        Box(Modifier.size(CrescentSide)) {
            if (on) CrescentMark(colors.primary, Modifier.fillMaxSize())
        }
    }
}
