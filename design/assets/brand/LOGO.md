# Psytify logo

The mark is **R3 Kiku** (decision D-018, owner choice 2026-12-08). It replaces the lava-lamp P, which is kept in
`directions/lava-lamp-p/` as the archive, next to the other explored directions in `directions/A` to `D`.

## Concept

Headphones over a ribbon fringe with a swallowtail, and a closed, listening eye. The eye is one winged lid stroke
with two falling lashes: nothing stares back, the character is absorbed in the music. The mark is one colour, flat,
with no gradient and no accent. The "vinyl" lives in the wordmark, as the tittle of the "i", the only place the warm
accent appears. It fits the Constitution: quiet, near-black, one restrained warm note, Japanese editorial restraint
without decoration.

## Construction

- Canvas 128 x 128, filled paths only (no strokes, no fonts, no filters). The drawing spans x 11 to 117 and y 13.7
  to 106, so the mass sits a little above the middle of the canvas; the tiles centre it optically (see below).
- Headphones: a thick arched band with two pill-shaped ear cups hanging at its ends.
- Fringe: one lock under the band, sweeping right to left across the hidden eye and ending in a swallowtail at the
  bottom; a tapered parting splits it into two locks, and a thin gap separates it from the band and the cup.
- Eye: a single closed lid stroke, winged at the outer corner, with two lashes falling from it.
- Small drawing (16 to 31 px): a heavier band, bolder gaps and a thicker lid so the eye still reads as a stroke; it
  spans x 8.5 to 119.5 and y 10 to 107.5.
- App icon: the full mark on a `#0B0B0C` rounded tile (radius 28.5 of 128), centred at (64, 65) and scaled 0.8255
  (about 68 % of the tile's width); the small icon uses the small drawing at 0.78.
- Android adaptive layers (108 x 108): the mark centred on its bounding box and scaled to the largest size whose
  furthest point stays inside the 66 dp safe circle (generator limit: radius 32.6 dp, currently scale 0.506).
- The wordmark is "Psytify" in Geist SemiBold, outlined, with optical kerning and a record-style tittle, set to the
  right of the mark. Its view box is 762.3 x 240 and includes about 22 units of padding on every side.

## Colours

Only palette colours (Constitution section 3); the mark never takes a gradient or the accent.

| Role | Hex | Token |
|---|---|---|
| Mark on dark | `#EAE9E6` | text-primary |
| App icon tile, Android adaptive background | `#0B0B0C` | background |
| Wordmark tittle on dark | `#B5A08A` | accent-warm |
| Mark and wordmark on light | `#0B0B0C` | background, as the ink |
| Mono files | `currentColor` | whatever the surface's text colour is |

The Android monochrome layer and the status bar vector are painted `#EAE9E6` and white: the system only reads their
alpha and tints them itself.

## Files (`design/assets/brand/`)

| File | Use |
|---|---|
| `psytify-mark.svg` | the mark in three layers (headphones, fringe, eye), `#EAE9E6`, for dark backgrounds. Source |
| `psytify-mark-small.svg` | the small drawing, `#EAE9E6`, 16 to 31 px on dark |
| `psytify-mark-mono.svg`, `psytify-mark-mono-small.svg` | one path, `fill="currentColor"`: tray, notifications, themed or dynamic-colour surfaces, light backgrounds. The first one is also the source of the Android `SimpIcons.PsytifyMark` |
| `psytify-wordmark.svg` | mark + "Psytify", one colour `#0B0B0C`, for light backgrounds |
| `psytify-wordmark-on-dark.svg` | the same in `#EAE9E6` with the `#B5A08A` tittle, for dark backgrounds. Source |
| `psytify-icon.svg`, `psytify-icon-small.svg` | the app icon (rounded tile); the full one is `design/assets/psytify.svg`, the small one fills 16, 24 and 32 in `icons/psytify.ico` (16, 24, 32, 48, 256) |
| `psytify-icon-foreground.svg`, `-background.svg`, `-monochrome.svg` | Android adaptive icon, 108 x 108; the foreground and monochrome layers stay inside the 66 dp safe circle |
| `directions/lava-lamp-p/` | the previous mark (lava-lamp P) and its files, archive only |

Sources, read but never rewritten by `design/tools/brand.py`: `psytify-mark.svg`, `psytify-mark-mono.svg`,
`psytify-mark-mono-small.svg`, `psytify-wordmark-on-dark.svg`. Everything else is derived from them:

- `python3 -I design/tools/brand.py` writes the derived SVGs, `design/assets/psytify.svg` and `design/assets/icons/`
  (`psytify.ico`, `psytify-256.png`, `psytify-512.png`).
- `python3 -I design/tools/launcher.py` writes the Android launcher mipmaps (all densities), the adaptive icon
  (`mipmap-anydpi-v26`), the background colour, the status bar vector `ic_stat_psytify.xml` and the system splash icon `ic_splash_kiku.xml` (the whole mark, 112 dp in a 288 dp square, D-025).
- `python3 -I design/tools/icons.py --mark-only` rewrites `PsytifyMark.kt` from `psytify-mark-mono.svg`.
- They rasterise with `rsvg-convert` when installed, else with Node and Playwright (`design/tools/rasterize.js`).

In the apps: desktop draws the mono mark through `desktop/src/md/brand.rs` (mono small from 16 to 31 dp), Android
draws `SimpIcons.PsytifyMark` (`PsytifyLogo`) in the text colour.

## Minimum sizes and clear space

- Full mark: 32 px. From 16 to 31 px use the small drawing. Below 16 px the mark is not used (the lid becomes a dash).
- Wordmark: 120 px wide.
- Clear space: the width of one ear cup (about a fifth of the mark's width) on every side.
- App icon: never below 16 px; 16, 24 and 32 use the small icon.
- Android adaptive layers: nothing outside the central 66 of 108 dp.

## Do

- Use `#EAE9E6` on dark and `#0B0B0C` on light, or `currentColor` through the mono files.
- Use the small drawing at small sizes.
- Put the app icon on its dark tile; on other surfaces use the mark or the wordmark directly.

## Don't

- Do not recolour the mark with a gradient, the accent or artwork colour; the accent belongs to the tittle only.
- Do not rotate, skew, outline, stretch, or add shadows or glow.
- Do not open the closed eye, add a pupil or a record to the mark, or straighten the swallowtail.
- Do not set the wordmark in another font.
- Do not use the old lava-lamp P anywhere.

## Known weakness

Below 24 px the closed lid is only a dash, close to a swoosh; the small drawing mitigates it but at 16 px the eye
and the lashes are suggested, not drawn.

## Desktop app icon and tray

- Windows: `design/assets/icons/psytify.ico` is embedded in the executable as icon resource 1 (`desktop/build.rs`,
  `desktop/psytify.rc`); GPUI loads it for the window and the taskbar, Explorer shows it for the file.
- Linux: the desktop entry, the release archive (`install.sh`), the Arch package and the Void template use `design/assets/psytify.svg` and
  `design/assets/icons/psytify-256.png`.
- Tray (Linux and Windows): `design/assets/icons/tray/psytify-{16,20,22,24,32,40,48,64}.png`, rasterised with
  `design/tools/rasterize.js` from `psytify-icon-small.svg` (below 32 px) and `psytify-icon.svg`.

