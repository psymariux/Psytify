//! Durations (ms) and easings (the reference design: `UIExt.rememberPaletteColor`, `AmbientThemeGlow.kt`,
//! `NowPlayingScreen.kt`, `NowPlayingContentM3Expressive.kt`, Compose defaults for navigation).

/// A cubic Bézier easing `(x1, y1, x2, y2)`, as CSS `cubic-bezier` and Compose `CubicBezierEasing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Easing(pub f32, pub f32, pub f32, pub f32);

/// Compose `FastOutSlowInEasing`, the default of `tween` and of the navigation transitions.
pub const FAST_OUT_SLOW_IN: Easing = Easing(0.4, 0.0, 0.2, 1.0);
/// Compose `LinearOutSlowInEasing` (entering elements).
pub const LINEAR_OUT_SLOW_IN: Easing = Easing(0.0, 0.0, 0.2, 1.0);
/// Compose `FastOutLinearInEasing` (leaving elements).
pub const FAST_OUT_LINEAR_IN: Easing = Easing(0.4, 0.0, 1.0, 1.0);
/// Compose `LinearEasing`.
pub const LINEAR: Easing = Easing(0.0, 0.0, 1.0, 1.0);

/// Colour fades: artwork palette, scheme switch, ambient glow (`tween(500)`).
pub const COLOR_FADE_MS: u32 = 500;
/// The M3 Expressive player's seed glide between tracks (`tween(800)`).
pub const SEED_GLIDE_MS: u32 = 800;
/// Screen transitions (`fadeIn + slideInHorizontally`, Compose default ~300 ms, `FAST_OUT_SLOW_IN`).
pub const NAV_MS: u32 = 300;
/// Sidebar header blur, sheet-like reveals (`tween(300)`).
pub const REVEAL_MS: u32 = 300;
/// Small state changes (`tween(200)`).
pub const SHORT_MS: u32 = 200;
/// Fullscreen lyrics: enter with `scaleIn(0.96) + fadeIn`, exit with fade.
pub const LYRICS_ENTER_MS: u32 = 300;
pub const LYRICS_EXIT_MS: u32 = 220;
pub const LYRICS_ENTER_SCALE: f32 = 0.96;
/// Player controls fade in fast, out relaxed (M3 Expressive canvas mode).
pub const CONTROLS_IN_MS: u32 = 180;
pub const CONTROLS_OUT_MS: u32 = 500;
/// Mini player marquee and progress sweeps (`3200` linear).
pub const MARQUEE_MS: u32 = 3200;
/// Crossfade rainbow cycle in the player (`1000` linear).
pub const RAINBOW_CYCLE_MS: u32 = 1000;
