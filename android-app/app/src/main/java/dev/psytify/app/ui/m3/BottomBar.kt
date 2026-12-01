// Derived from SimpMusic (GPL-3.0, https://github.com/maxrave-dev/SimpMusic):
// composeApp/src/commonMain/kotlin/com/maxrave/simpmusic/ui/component/AppBottomNavigationBar.kt
// (FlatTabBar, FlatSearchButton, unfoldingTabs, foldedCircle) and
// composeApp/src/androidMain/kotlin/com/maxrave/simpmusic/ui/component/LiquidGlassAppBottomNavigationBar.android.kt
// (the folding phone bar with the mini player).
// Changes: the glass is `Modifier.glass` (flat in Material and AMOLED); the ConstraintLayout morph between the two
// constraint sets is a Layout driven by one animated fold fraction (constraintlayout-compose is not a
// dependency here); tabs are Psytify's (Home, Libreria, Profilo) with Search as the round button.
package dev.psytify.app.ui.m3

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.psytify.app.design.LocalReduceMotion
import dev.psytify.app.ui.icon.Home
import dev.psytify.app.ui.icon.LibraryMusic
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.Search
import dev.psytify.app.ui.icon.SimpIcons
import kotlin.math.roundToInt

/** How long the bar takes to morph between the tab bar and the folded circle. */
private const val BAR_MORPH_MS = 300
private val BarEdgePadding = 16.dp
private val SearchGap = 12.dp
private val SearchSize = 56.dp
private val FlatTabWidth = 96.dp
private val FlatBarHeight = 64.dp
private val FlatIndicatorHeight = 56.dp
private val CapsuleInset = 6.dp
internal val CollapsedBarSize = 48.dp
private val MiniPlayerHeight = 56.dp
private val MiniPlayerPadding = 16.dp
private val MiniPlayerGap = 8.dp

/** The bar's places. Search is the round button beside the capsule, not a tab in it. */
enum class BarTab(val label: String, val icon: ImageVector) {
    HOME("Home", SimpIcons.Home),
    LIBRARY("Libreria", SimpIcons.LibraryMusic),
    PROFILE("Profilo", SimpIcons.Person),
    SEARCH("Cerca", SimpIcons.Search),
}

private val CapsuleTabs = listOf(BarTab.HOME, BarTab.LIBRARY, BarTab.PROFILE)

/**
 * The floating phone bar: capsule of tabs plus the Search button and, above them, the mini player.
 * Folded ([expanded] false: the page scrolls down, or Search is open) the capsule shrinks to a circle
 * holding the selected tab and the mini player slides in beside it; a tap on the circle opens it.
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
        animationSpec = if (still) snap() else tween(BAR_MORPH_MS),
        label = "barMorph",
    )
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .padding(WindowInsets.navigationBars.asPaddingValues())
            .padding(bottom = 8.dp),
    ) {
        val capsuleBudget = maxWidth - BarEdgePadding * 2 - SearchGap - SearchSize
        val capsuleWidth = flatTabBarWidth(CapsuleTabs.size, capsuleBudget)
        val collapsedCircle: @Composable () -> Unit = {
            Box(
                Modifier
                    .fillMaxSize()
                    .clickable(enabled = !expanded, onClickLabel = "Apri la barra", onClick = onExpand),
                contentAlignment = Alignment.Center,
            ) {
                Icon(selected.icon, contentDescription = selected.label, tint = MaterialTheme.colorScheme.primary)
            }
        }
        Layout(
            content = {
                // The toolbar: exactly two children, capsule and Search, for the inner policy.
                Layout(
                    content = {
                        FlatTabBar(
                            selected = selected,
                            availableWidth = capsuleBudget,
                            onTabSelected = onSelect,
                            collapsedContent = collapsedCircle,
                        )
                        FlatSearchButton(selected = selected == BarTab.SEARCH, onClick = { onSelect(BarTab.SEARCH) })
                    },
                ) { measurables, constraints ->
                    val folded = CollapsedBarSize.roundToPx()
                    val capsule = capsuleWidth.roundToPx()
                    val gap = SearchGap.roundToPx()
                    val search = SearchSize.roundToPx()
                    val expandedWidth = capsule + gap + search
                    val width = constraints.maxWidth
                    val height = constraints.maxHeight
                    val progress = ((width - folded).toFloat() / (expandedWidth - folded).coerceAtLeast(1)).coerceIn(0f, 1f)
                    val bar = measurables[0].measure(Constraints.fixed(lerp(folded, capsule, progress), height))
                    val fab = measurables[1].measure(Constraints.fixed(search, search))
                    val fabAlpha = ((progress - 0.5f) / 0.5f).coerceIn(0f, 1f)
                    layout(width, height) {
                        bar.placeRelative(0, 0)
                        if (fabAlpha > 0f) {
                            fab.placeRelativeWithLayer(capsule + gap, (height - search) / 2) {
                                alpha = fabAlpha
                                scaleX = lerp(0.8f, 1f, fabAlpha)
                                scaleY = scaleX
                            }
                        }
                    }
                }
                miniPlayer?.invoke(Modifier)
            },
        ) { measurables, constraints ->
            val full = constraints.maxWidth
            val edge = BarEdgePadding.roundToPx()
            val folded = CollapsedBarSize.roundToPx()
            val barHeight = FlatBarHeight.roundToPx()
            val expandedToolbar = capsuleWidth.roundToPx() + SearchGap.roundToPx() + SearchSize.roundToPx()
            val toolbarWidth = lerp(folded, expandedToolbar, unfold)
            val toolbarHeight = lerp(folded, barHeight, unfold)
            // Open, the toolbar is centred between the edge paddings; folded, it sits at the start edge.
            val toolbarX = lerp(edge, edge + ((full - 2 * edge - expandedToolbar) / 2).coerceAtLeast(0), unfold)
            val mini = measurables.getOrNull(1)
            val miniH = MiniPlayerHeight.roundToPx()
            val pad = MiniPlayerPadding.roundToPx()
            val gap = MiniPlayerGap.roundToPx()
            val height = if (mini != null) {
                lerp(maxOf(miniH, folded), barHeight + gap + miniH, unfold)
            } else {
                toolbarHeight
            }
            val toolbar = measurables[0].measure(Constraints.fixed(toolbarWidth, toolbarHeight))
            val toolbarY = height - toolbarHeight
            layout(full, height) {
                toolbar.placeRelative(toolbarX, toolbarY)
                if (mini != null) {
                    // Open: full width above the bar. Folded: after the circle, centred on it.
                    val openX = pad
                    val openW = full - 2 * pad
                    val openY = toolbarY - gap - miniH
                    val foldX = edge + folded + gap
                    val foldW = full - foldX - pad
                    val foldY = height - folded + (folded - miniH) / 2
                    val placeable = mini.measure(Constraints.fixed(lerp(foldW, openW, unfold).coerceAtLeast(0), miniH))
                    placeable.placeRelative(lerp(foldX, openX, unfold), lerp(foldY, openY, unfold))
                }
            }
        }
    }
}

/**
 * The flat capsule of tabs. It can be handed any width from the folded circle up to its full width:
 * the surface follows that width, the tabs keep their full-width layout and are uncovered from the
 * start edge, and folded it shows [collapsedContent] instead.
 */
@Composable
private fun FlatTabBar(
    selected: BarTab,
    availableWidth: Dp,
    onTabSelected: (BarTab) -> Unit,
    collapsedContent: @Composable () -> Unit,
) {
    val tabs = CapsuleTabs
    val capsuleColor = MaterialTheme.colorScheme.surfaceContainer
    val indicatorColor = if (isGlass()) Color.White.copy(alpha = 0.16f) else MaterialTheme.colorScheme.surfaceContainerHighest
    val tabWidth = flatTabWidth(tabs.size, availableWidth)
    val fullWidth = tabWidth * tabs.size + CapsuleInset * 2
    val selectedPosition = tabs.indexOf(selected)
    var dragPosition by remember { mutableStateOf<Float?>(null) }
    val still = LocalReduceMotion.current
    val indicatorOffset by animateDpAsState(
        tabWidth * (dragPosition ?: selectedPosition.coerceAtLeast(0).toFloat()),
        animationSpec = if (dragPosition != null || still) snap() else spring(stiffness = Spring.StiffnessMedium, visibilityThreshold = Dp.VisibilityThreshold),
        label = "flatBarIndicator",
    )
    val activePosition = dragPosition?.roundToInt() ?: selectedPosition
    val isLtr = LocalLayoutDirection.current == LayoutDirection.Ltr
    Box(
        Modifier
            .height(FlatBarHeight)
            .width(fullWidth)
            .glass(RoundedCornerShape(FlatBarHeight / 2), capsuleColor)
            .clip(RoundedCornerShape(FlatBarHeight / 2)),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(Modifier.matchParentSize().unfoldingTabs(fullWidth)) {
            Box(
                Modifier
                    .wrapContentSize(Alignment.CenterStart, unbounded = true)
                    .size(fullWidth, FlatBarHeight)
                    .padding(horizontal = CapsuleInset)
                    .pointerInput(tabWidth, isLtr) {
                        fun positionAt(x: Float): Float {
                            val fromStart = if (isLtr) x else size.width - x
                            return (fromStart / tabWidth.toPx() - 0.5f).coerceIn(0f, tabs.lastIndex.toFloat())
                        }
                        detectHorizontalDragGestures(
                            onDragStart = { dragPosition = positionAt(it.x) },
                            onDragEnd = {
                                val target = dragPosition?.roundToInt()?.let(tabs::getOrNull)
                                dragPosition = null
                                if (target != null && target != selected) onTabSelected(target)
                            },
                            onDragCancel = { dragPosition = null },
                        ) { change, _ ->
                            change.consume()
                            dragPosition = positionAt(change.position.x)
                        }
                    },
                contentAlignment = Alignment.CenterStart,
            ) {
                if (activePosition >= 0) {
                    Box(
                        Modifier
                            .offset(x = indicatorOffset)
                            .size(width = tabWidth, height = FlatIndicatorHeight)
                            .clip(RoundedCornerShape(FlatIndicatorHeight / 2))
                            .background(indicatorColor),
                    )
                }
                Row {
                    tabs.forEachIndexed { position, tab ->
                        val on = position == activePosition
                        val contentColor = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
                        Column(
                            Modifier
                                .width(tabWidth)
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(FlatIndicatorHeight / 2))
                                .clickable { onTabSelected(tab) }
                                .semantics {
                                    role = Role.Tab
                                    this.selected = tab == selected
                                },
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            CompositionLocalProvider(LocalContentColor provides contentColor) {
                                Icon(tab.icon, contentDescription = null)
                            }
                            Text(tab.label, style = MaterialTheme.typography.bodySmall, color = contentColor, maxLines = 1)
                        }
                    }
                }
            }
        }
        Box(Modifier.matchParentSize().foldedCircle(fullWidth), contentAlignment = Alignment.Center) {
            collapsedContent()
        }
    }
}

/** The flat round Search button beside the capsule, lit while Search is open. */
@Composable
private fun FlatSearchButton(selected: Boolean, onClick: () -> Unit) {
    val color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
    Box(
        Modifier
            .size(FlatIndicatorHeight)
            .glass(CircleShape, if (selected) MaterialTheme.colorScheme.surfaceContainerHighest else MaterialTheme.colorScheme.surfaceContainer)
            .clip(CircleShape)
            .clickable(onClick = onClick)
            .semantics {
                contentDescription = "Cerca"
                role = Role.Tab
                this.selected = selected
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(SimpIcons.Search, contentDescription = null, tint = color)
    }
}

private fun flatTabWidth(tabsCount: Int, availableWidth: Dp): Dp =
    ((availableWidth - CapsuleInset * 2) / tabsCount).coerceAtMost(FlatTabWidth)

private fun flatTabBarWidth(tabsCount: Int, availableWidth: Dp): Dp =
    flatTabWidth(tabsCount, availableWidth) * tabsCount + CapsuleInset * 2

private fun Density.foldProgress(width: Int, fullWidth: Dp): Float {
    val folded = CollapsedBarSize.roundToPx()
    return ((width - folded).toFloat() / (fullWidth.roundToPx() - folded).coerceAtLeast(1)).coerceIn(0f, 1f)
}

/** The tabs, laid out at the bar's full width: they fade in once the folded icon has gone. */
private fun Modifier.unfoldingTabs(fullWidth: Dp): Modifier = layout { measurable, constraints ->
    val progress = foldProgress(constraints.maxWidth, fullWidth)
    val placeable = measurable.measure(constraints)
    layout(placeable.width, placeable.height) {
        val tabsAlpha = ((progress - 0.3f) / 0.7f).coerceIn(0f, 1f)
        if (tabsAlpha > 0f) placeable.placeRelativeWithLayer(0, 0) { alpha = tabsAlpha }
    }
}

/** The folded circle's content: a square at the bar's start, faded out as it unfolds. */
private fun Modifier.foldedCircle(fullWidth: Dp): Modifier = layout { measurable, constraints ->
    val progress = foldProgress(constraints.maxWidth, fullWidth)
    val size = CollapsedBarSize.roundToPx()
    val placeable = measurable.measure(Constraints.fixed(size, size))
    layout(constraints.maxWidth, constraints.maxHeight) {
        val circleAlpha = (1f - progress / 0.4f).coerceIn(0f, 1f)
        if (circleAlpha > 0f) {
            placeable.placeRelativeWithLayer(0, (constraints.maxHeight - size) / 2) { alpha = circleAlpha }
        }
    }
}

private fun lerp(start: Int, stop: Int, fraction: Float): Int = start + ((stop - start) * fraction).roundToInt()

private fun lerp(start: Float, stop: Float, fraction: Float): Float = start + (stop - start) * fraction
