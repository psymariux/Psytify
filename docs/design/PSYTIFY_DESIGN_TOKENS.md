# Psytify design tokens

Status: v2, 2026-11-29. The UI is the reference design's (Material 3, dark first, colour from the artwork, Poppins),
by owner decision. The pixel system
(`PSYTIFY_PIXEL_TOKENS.md` and the other `PSYTIFY_*` documents here) is superseded and stays only while
pixel screens remain.

Every value lives in `psytify-design` (`design/src/m3/`) as plain data; frontends convert, never copy:
GPUI through `desktop/src/theme.rs`, Compose through the generated `PsytifyM3.kt`
(`cargo run -p psytify-mobile-gen --bin kotlin-tokens`; a test fails when it is stale) and `M3Theme.kt`.

## Colour

- **Schemes** (`m3::scheme`): every Material 3 role (48, fixed roles included). `DARK` (default), `LIGHT`
  and `AMOLED` are generated from the seed `#8ECAE6` with TonalSpot, standard contrast, spec 2021
  (material-color-utilities via the `material-colors` crate; a test regenerates them and checks a sample
  against an independent port). Light pins the surfaces to the reference design's neutral grey ramp (page `#FAFAFA`);
  AMOLED makes page and surface black. `Scheme::from_seed(seed, brightness, variant)` builds any other.
- **From the artwork** (`core/src/artwork/`): `Core::artwork_theme(url)` gives, once per cover (LRU of 24),
  the cover's seed (Celebi + Score, the app seed if none suits) with its TonalSpot dark/light and Vibrant
  schemes; the kmpalette swatches; `player` (the Now Playing gradient top, ending in `PLAYER_BACKDROP`),
  `immersive` (detail-page background: dominant swatch darkened by `0.35 + 0.45 * luma` in Oklab), the Home
  glow tint (dark: x0.45, light: 85 % towards white); and a 96 px pre-blurred copy of the cover for blurred
  backgrounds. Kotlin: `PsytifyCore.artworkTheme(url)`, `M3Scheme.toColorScheme()`.
- **Semantic** (`m3::color`): heart `#FF4081`, active lyric `#FFFF00`, shimmer, overlays, desktop window
  (`#000` / `#FFF`) and panel (`#121212`), immersive text (white, `#A8A8A8`), soft ripple alphas.
- Colour changes fade over 500 ms (`COLOR_FADE_MS`). Gradients use smoothstep with 24 stops (no bands).

## Type (`m3::type_`)

Poppins, as the reference design loads it (Medium for every weight; Compose synthesises the bold, GPUI uses the real
Bold for 600 and 700), Space Mono for monospaced labels. Sizes in sp: titleSmall 13/600, titleMedium 18/600,
titleLarge 25/700, bodySmall 11, bodyMedium 13, bodyLarge 18, displayLarge 20, headlineMedium 20/700,
headlineLarge 23/700, labelMedium 16/700, labelSmall 14/600. Titles take `onBackground`, the rest
`onSurfaceVariant`. Line height is the font's own (1.4 em for Poppins).

## Shape, space, elevation, motion

- Radii (`m3::shape`, dp): artwork 4, card 8, desktop panel 12, menu 16, pill 24, full.
- Space (`m3::space`): Home gutter 15, player gutter 20, gaps 8, rows 56 (desktop Quick picks 64), top bar
  56, sidebar 280 / 72, capsule player 60 tall and 20 from the bottom, Now Playing panel
  `(window - 80) * 0.35 - 8`, window 1500 x 860, compact layout below 600.
- Elevation (`m3::elevation`): tonal only (`surface_container*`), no drop shadows.
- Motion (`m3::motion`): colour 500 ms, navigation 300 ms fast-out-slow-in, short 200 ms, fullscreen lyrics
  300 in (scale 0.96) / 220 out, marquee 3200 ms linear.

## Rules

- Colours and measurements come only from these tokens. Gradients, blur and artwork tint are allowed as
  the reference design uses them; liquid glass is replaced by the reference design's flat fallback; blur only where it is cheap
  (prefer the core's pre-blurred backdrop to a live blur). No web UI.
- Nothing computes colour per frame: palette, schemes and blur come from the core once per cover.
