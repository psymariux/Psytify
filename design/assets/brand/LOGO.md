# Psytify logo

## Concept

A **lava-lamp P**: a fat, poured letter, one round head with a teardrop counter, a bulging stem that joins it
with a gooey fillet, and a few bubbles rising from the base. "Psy" is the slow, warm, hypnotic movement of a
lava lamp; the gradient is the wax lit from below (amber at the top, hot pink, then violet at the base). It is
soft and friendly like a Material 3 icon but has a silhouette nobody else has. The wordmark is hand-built from
lines and arcs (a round monoline, no font), filled with the same gradient; the i-dot sheds two bubbles.

The other directions explored (Nastro mascot, op-art vortex, folded ribbon sticker) are kept in
`directions/` as the archive; `design/tools/brand_directions.py` generates them and holds the shared geometry.

## Construction

- Canvas 128 x 128. Head: circle centre (66, 46), radius 35; counter: a teardrop at about (72, 46).
- Stem: a hand-drawn blob from x 31 to 66, widest at the base (y 116), with a waist at y 84; a fillet curve fills
  the corner where the stem meets the head.
- Bubbles: circles of radius 8, 4.5 and 3.2 near the base on the right; a gloss highlight at the top left
  (white at 30 %) and a small one on the base.
- Small variant (16 to 32 px): a bolder head (radius 38), a round counter (radius 13.5), a plain capsule
  stem; no bubbles, no gloss.
- Everything is exact geometry in filled paths (`design/tools/brand.py` regenerates all files and the icons).

## Colours

| Role | Hex |
|---|---|
| Gradient top (amber) | `#FFB02E` at 0 |
| Gradient middle (hot pink) | `#FF4F7B` at 0.45 |
| Gradient bottom (violet) | `#9B3DFF` at 1 |
| Wordmark on dark: pink / violet | `#FF5C8A` / `#B27BFF` (lighter stops for contrast) |
| App icon tile | `#1B0B3F` to `#0A0420`, top left to bottom right |
| Android adaptive background | `#140736` (solid) |
| Gloss | white at 30 % opacity |

The gradient is vertical on the mark (y 8 to 120) and horizontal on the wordmark text. In the app, the mark
may be recoloured with the artwork-driven colour only through the mono files.

## Files (`design/assets/brand/`)

| File | Use |
|---|---|
| `psytify-mark.svg` | the mark, full colour |
| `psytify-mark-small.svg` | the mark for 16 to 32 px |
| `psytify-mark-mono.svg`, `psytify-mark-mono-small.svg` | one colour, `fill="currentColor"`: tray, notifications, themed or dynamic-colour surfaces |
| `psytify-wordmark.svg` | mark + "Psytify", for light backgrounds |
| `psytify-wordmark-on-dark.svg` | the same with the lighter gradient stops, for dark backgrounds |
| `psytify-icon.svg`, `psytify-icon-small.svg` | the app icon (rounded tile); the full one is `design/assets/psytify.svg`, the small one fills 16/24/32 in `icons/psytify.ico` |
| `psytify-icon-foreground.svg`, `-background.svg`, `-monochrome.svg` | Android adaptive icon, 108 x 108; the foreground and monochrome layers stay inside the 66 dp safe circle |

Android: `design/tools/launcher.py` writes the launcher mipmaps, the adaptive icon (`mipmap-anydpi-v26`), the
background colour and the status bar vector from the same geometry.

## Minimum sizes and clear space

- Full mark: 40 px. From 16 to 39 px use the small variant. Bubbles only from 64 px up.
- Wordmark: 120 px wide.
- Clear space: one quarter of the mark's height (about the counter's diameter) on every side, bubbles included.
- Android adaptive layers: nothing outside the central 66 of 108.

## Do

- Use the gradient only vertical on the mark and horizontal on the wordmark, with the stops above.
- Use the small variant at small sizes and the mono files for single-colour or themed uses.
- Put the icon on its dark tile; on light backgrounds use the mark or the wordmark directly.

## Don't

- Do not rotate, skew, outline or add shadows or glow; do not stretch.
- Do not recolour the gradient, reverse it, or put it on an orange, pink or violet background.
- Do not redraw the stem straight, close the counter or add more bubbles.
- Do not set the wordmark in another font or without its gradient.
