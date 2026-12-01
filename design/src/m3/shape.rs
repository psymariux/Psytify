//! Corner radii in dp (the reference design: `ArtworkShape` in `ui/theme/Theme.kt`, desktop shell in `App.kt`,
//! `DesktopSidebar.kt`). A pill is half the height: use [`FULL`].

/// Every cover, thumbnail and sleeve.
pub const ARTWORK: f32 = 4.0;
/// Small cards and tiles.
pub const CARD: f32 = 8.0;
/// Desktop panels floating on the window.
pub const PANEL: f32 = 12.0;
/// Account menu, sheets' top corners, menus.
pub const MENU: f32 = 16.0;
/// Sidebar items, capsule player, glass buttons.
pub const PILL: f32 = 24.0;
/// Fully rounded (chips, round buttons, avatars): larger than any half height.
pub const FULL: f32 = 1000.0;
