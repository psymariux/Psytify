//! Colours outside the Material scheme (the reference design `ui/theme/Color.kt`, `Theme.kt` `AppColors`, and the
//! player's backdrop in `ui/screen/player/content/NowPlayingContentState.kt`). `Rgba` is `[R, G, B, A]`.

use crate::tokens::color::Rgba;

/// Liked state: heart buttons, favourite tiles.
pub const FAVORITE: Rgba = Rgba::rgb(0xFF, 0x40, 0x81);
/// The lyric line being sung (and translation lines).
pub const LYRIC_ACTIVE: Rgba = Rgba::rgb(0xFF, 0xFF, 0x00);
/// Shimmer skeleton, dark theme: fill and moving line.
pub const SHIMMER_BACKGROUND: Rgba = Rgba([0x38, 0x37, 0x37, 0x7E]);
pub const SHIMMER_LINE: Rgba = Rgba::rgb(0x4D, 0x48, 0x48);
/// Shimmer skeleton, light theme.
pub const SHIMMER_BACKGROUND_LIGHT: Rgba = Rgba([0xDC, 0xD8, 0xD8, 0x7E]);
pub const SHIMMER_LINE_LIGHT: Rgba = Rgba::rgb(0xCF, 0xC8, 0xC8);
/// Overlays over artwork (dark in both themes).
pub const OVERLAY: Rgba = Rgba([0x24, 0x24, 0x24, 0x32]);
pub const OVERLAY_HEAVY: Rgba = Rgba([0x24, 0x24, 0x24, 0x8F]);

/// Desktop window behind the panels, dark and light.
pub const DESKTOP_WINDOW_DARK: Rgba = Rgba::rgb(0, 0, 0);
pub const DESKTOP_WINDOW_LIGHT: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
/// Desktop panels in the dark theme (AMOLED: black; light: the scheme's `surface_container`).
pub const DESKTOP_PANEL_DARK: Rgba = Rgba::rgb(0x12, 0x12, 0x12);

/// Where the Now Playing gradient lands (`PlayerBackdropColor`).
pub const PLAYER_BACKDROP: Rgba = Rgba::rgb(0x12, 0x12, 0x12);

/// Immersive (forced dark) screens: titles and body text (`Typo.kt` with `forceDark`).
pub const IMMERSIVE_TITLE: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
pub const IMMERSIVE_BODY: Rgba = Rgba::rgb(0xA8, 0xA8, 0xA8);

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
