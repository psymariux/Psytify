//! Colours outside the Material scheme (the reference design `ui/theme/Color.kt`, `Theme.kt` `AppColors`, and the
//! player's backdrop in `ui/screen/player/content/NowPlayingContentState.kt`). `Rgba` is `[R, G, B, A]`.

use crate::tokens::color::Rgba;

/// Liked state: heart buttons, favourite tiles. A muted rose, per the Constitution.
pub const FAVORITE: Rgba = Rgba::rgb(0xD9, 0x6B, 0x86);
/// The lyric line being sung (and translation lines): the primary text colour, per the Constitution.
pub const LYRIC_ACTIVE: Rgba = Rgba::rgb(0xEA, 0xE9, 0xE6);
/// Shimmer skeleton, dark theme: fill and moving line (Constitution border/ground steps).
pub const SHIMMER_BACKGROUND: Rgba = Rgba([0x34, 0x34, 0x38, 0x7E]);
pub const SHIMMER_LINE: Rgba = Rgba::rgb(0x47, 0x47, 0x4B);
/// Shimmer skeleton, light theme.
pub const SHIMMER_BACKGROUND_LIGHT: Rgba = Rgba([0xDC, 0xD8, 0xD8, 0x7E]);
pub const SHIMMER_LINE_LIGHT: Rgba = Rgba::rgb(0xCF, 0xC8, 0xC8);
/// Overlays over artwork (dark in both themes), tinted with the Constitution's background.
pub const OVERLAY: Rgba = Rgba([0x0B, 0x0B, 0x0C, 0x32]);
pub const OVERLAY_HEAVY: Rgba = Rgba([0x0B, 0x0B, 0x0C, 0x8F]);

/// Desktop window behind the panels, dark (the Constitution's background) and light.
pub const DESKTOP_WINDOW_DARK: Rgba = Rgba::rgb(0x0B, 0x0B, 0x0C);
pub const DESKTOP_WINDOW_LIGHT: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
/// Desktop panels in the dark theme (the Constitution's surface; light: the scheme's `surface_container`).
pub const DESKTOP_PANEL_DARK: Rgba = Rgba::rgb(0x15, 0x15, 0x17);

/// Where the Now Playing gradient lands (`PlayerBackdropColor`): the Constitution's background.
pub const PLAYER_BACKDROP: Rgba = Rgba::rgb(0x0B, 0x0B, 0x0C);

/// Immersive (forced dark) screens: titles and body text, following the Constitution's text tiers.
pub const IMMERSIVE_TITLE: Rgba = Rgba::rgb(0xEA, 0xE9, 0xE6);
pub const IMMERSIVE_BODY: Rgba = Rgba::rgb(0xAC, 0xAC, 0xAE);

/// Ripple / state-layer alphas, softer than Material's (`SoftRippleConfiguration`).
pub const RIPPLE_PRESSED: f32 = 0.04;
pub const RIPPLE_HOVERED: f32 = 0.03;
pub const RIPPLE_FOCUSED: f32 = 0.04;
pub const RIPPLE_DRAGGED: f32 = 0.06;

/// Ambient glow (`AmbientThemeGlow.kt`): the artwork tint is multiplied by this in the dark theme...
pub const GLOW_DARK_FACTOR: f32 = 0.45;
/// ...and mixed this far towards white in the light theme.
pub const GLOW_LIGHT_TO_WHITE: f32 = 0.85;
/// Gradient angle of the glow, degrees.
pub const GLOW_ANGLE_DEG: f32 = 25.0;
/// Stops of the smoothstep scrims and glows (`smoothScrimBrush`): no visible bands.
pub const SCRIM_STEPS: u32 = 24;
