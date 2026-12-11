package dev.psytify.app.ui.m3

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.psytify.app.design.PsytifyLayout
import dev.psytify.app.ui.icon.Home
import dev.psytify.app.ui.icon.LibraryMusic
import dev.psytify.app.ui.icon.Person
import dev.psytify.app.ui.icon.Search
import dev.psytify.app.ui.icon.SimpIcons

/** The mini player's card: its height and how far it stays from the screen's edges. */
internal val MiniPlayerHeight = 64.dp
private val MiniPlayerInset = PsytifyLayout.S3

/** The fade above the bar, where the page dissolves into the bar's black: content may lie under it. */
internal val BottomBarFade = PsytifyLayout.S6

/** The bar's places, in the order the bar shows them. */
enum class BarTab(val label: String, val icon: ImageVector) {
    HOME("Home", SimpIcons.Home),
    LIBRARY("Libreria", SimpIcons.LibraryMusic),
    PROFILE("Profilo", SimpIcons.Person),
    SEARCH("Cerca", SimpIcons.Search),
}

private val BarOrder = listOf(BarTab.HOME, BarTab.SEARCH, BarTab.LIBRARY, BarTab.PROFILE)

/**
 * The phone's bottom bar (D-017, D-020): the standard Material 3 navigation bar on the page's own black, fading up
 * into the content. Always icon and label at a fixed height; the chosen place gets Material's pill indicator behind
 * its icon (the secondary container of the scheme, no glow) and the normal ripple. Above it the mini player floats
 * as an inset card.
 */
@Composable
fun PsytifyBottomBar(
    selected: BarTab,
    onSelect: (BarTab) -> Unit,
    modifier: Modifier = Modifier,
    miniPlayer: (@Composable (Modifier) -> Unit)? = null,
) {
    val page = MaterialTheme.colorScheme.background
    Column(modifier.fillMaxWidth()) {
        // The page fades into the bar's black above it: no edge, no slab.
        Spacer(
            Modifier
                .fillMaxWidth()
                .height(BottomBarFade)
                .background(Brush.verticalGradient(0f to page.copy(alpha = 0f), 1f to page.copy(alpha = 0.94f))),
        )
        Column(
            Modifier
                .fillMaxWidth()
                .background(Brush.verticalGradient(0f to page.copy(alpha = 0.94f), 0.3f to page)),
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
            // Transparent: the column above paints the black; the bar pads the gesture area itself.
            NavigationBar(containerColor = Color.Transparent, tonalElevation = 0.dp) {
                BarOrder.forEach { tab ->
                    val on = tab == selected
                    NavigationBarItem(
                        selected = on,
                        onClick = { onSelect(tab) },
                        icon = { Icon(tab.icon, contentDescription = null, modifier = Modifier.size(PsytifyLayout.S5)) },
                        label = {
                            Text(
                                tab.label,
                                style = MaterialTheme.typography.bodySmall.copy(
                                    fontSize = 12.sp,
                                    fontWeight = if (on) FontWeight.Medium else FontWeight.Normal,
                                ),
                                maxLines = 1,
                            )
                        },
                        alwaysShowLabel = true,
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = MaterialTheme.colorScheme.onSecondaryContainer,
                            selectedTextColor = MaterialTheme.colorScheme.onSurface,
                            indicatorColor = MaterialTheme.colorScheme.secondaryContainer,
                            unselectedIconColor = MaterialTheme.colorScheme.onSurfaceVariant,
                            unselectedTextColor = MaterialTheme.colorScheme.onSurfaceVariant,
                        ),
                    )
                }
            }
        }
    }
}
