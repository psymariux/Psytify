//! Gutters, gaps and component sizes in dp (the reference design: `App.kt`, `HomeScreen.kt`, `MiniPlayer.kt`,
//! `DesktopSidebar.kt`, `NowPlayingContentSpotify.kt`, `DesktopApp.kt`). Values not here are read from the cited file.

// Gutters and gaps.
/// Home side padding and list spacing.
pub const HOME_GUTTER: f32 = 15.0;
/// Now Playing side padding (artwork, controls).
pub const PLAYER_GUTTER: f32 = 20.0;
/// Mini player side padding on the phone.
pub const MINI_PLAYER_GUTTER: f32 = 16.0;
/// Gap between items of a shelf and between rows of a `LazyColumn`.
pub const ITEM_GAP: f32 = 8.0;
/// Gap between desktop panels and around them (top, sides).
pub const PANEL_GAP: f32 = 8.0;

// Rows and bars.
/// Top bar row (Home, Search).
pub const TOP_BAR_H: f32 = 56.0;
/// List row (song, artist, Quick picks on Android).
pub const ROW_H: f32 = 56.0;
/// Quick picks row on the desktop.
pub const ROW_H_DESKTOP: f32 = 64.0;
/// Thumbnail of a list row, and the artist circle in search results.
pub const ROW_THUMB: f32 = 56.0;
/// Search field height.
pub const SEARCH_FIELD_H: f32 = 56.0;
/// Account avatar in the Home top bar, and its menu width.
pub const AVATAR: f32 = 44.0;
pub const ACCOUNT_MENU_W: f32 = 280.0;
/// Artist avatar in a shelf header.
pub const SHELF_AVATAR: f32 = 40.0;

// Covers and tiles.
/// Square shelf cover (the reference design: 160-180).
pub const SHELF_COVER: f32 = 160.0;
pub const SHELF_COVER_LARGE: f32 = 180.0;
/// Video card width (16:9).
pub const VIDEO_CARD_W: f32 = 200.0;
/// Mood / genre tile width.
pub const MOOD_TILE_W: f32 = 210.0;
/// Detail page cover (playlist, album): 200-224.
pub const DETAIL_COVER: f32 = 224.0;
/// Quick picks block height (4 rows): Android, desktop.
pub const QUICK_PICKS_H: f32 = 224.0;
pub const QUICK_PICKS_H_DESKTOP: f32 = 256.0;
/// Grid items never grow beyond this in landscape.
pub const GRID_ITEM_MAX: f32 = 400.0;

// Ambient glow.
pub const GLOW_H: f32 = 360.0;
pub const GLOW_SCRIM_H: f32 = 180.0;

// Players.
/// Phone mini player card (60 with its gap) and its cover radius.
pub const MINI_PLAYER_H: f32 = 56.0;
pub const MINI_PLAYER_SLOT_H: f32 = 60.0;
/// Desktop capsule player: height, distance from the window bottom, cover.
pub const CAPSULE_H: f32 = 60.0;
pub const CAPSULE_BOTTOM: f32 = 20.0;
pub const CAPSULE_COVER: f32 = 32.0;
/// Bottom padding of scrolling content under the capsule.
pub const CONTENT_BOTTOM_PAD: f32 = 80.0;
/// Round play / pause button of Now Playing.
pub const PLAY_BUTTON: f32 = 72.0;

// Desktop shell.
/// Window at first start.
pub const WINDOW_W: f32 = 1500.0;
pub const WINDOW_H: f32 = 860.0;
/// Below this width the phone layout (bottom bar) is used.
pub const COMPACT_MAX_W: f32 = 600.0;
/// Sidebar expanded and collapsed; its nav items and buttons.
pub const SIDEBAR_W: f32 = 280.0;
pub const SIDEBAR_COLLAPSED_W: f32 = 72.0;
pub const NAV_ITEM_H: f32 = 48.0;
pub const SIDEBAR_BUTTON: f32 = 36.0;
pub const SIDEBAR_ROW_COVER: f32 = 48.0;
/// Navigation rail on Android tablets.
pub const RAIL_W: f32 = 80.0;
/// Now Playing side panel: `(window - RAIL_W) * NOW_PANEL_SHARE - PANEL_GAP`, never wider than
/// [`NOW_PANEL_MAX`]: widens the right deck comfortably on standard/wide desktop windows so the
/// artwork and video slot breathe without crowding the page column.
pub const NOW_PANEL_SHARE: f32 = 0.32;
/// The widest the panel gets: 400 dp cover plus 16 dp side gutters (`STAGE_SIDE = S4`).
pub const NOW_PANEL_MAX: f32 = 432.0;

/// Width of the desktop Now Playing panel for a window width.
pub fn now_panel_width(window_w: f32) -> f32 {
    ((window_w - RAIL_W) * NOW_PANEL_SHARE - PANEL_GAP).clamp(0.0, NOW_PANEL_MAX)
}

#[cfg(test)]
mod tests {
    #[test]
    fn now_panel_follows_reference() {
        assert_eq!(super::now_panel_width(1500.0), super::NOW_PANEL_MAX);
        assert_eq!(
            super::now_panel_width(1000.0),
            (1000.0 - super::RAIL_W) * super::NOW_PANEL_SHARE - super::PANEL_GAP
        );
        assert_eq!(super::now_panel_width(0.0), 0.0);
    }
}
