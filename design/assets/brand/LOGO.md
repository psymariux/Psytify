# Psytify logo

## Concept

A single ribbon that is both the letter **P** and a psy-spiral: it rises as the stem, curls over into the
bowl and winds inward into a small hook. One continuous gesture, rounded ends, no corners. The ribbon is a nod
to Nastro, the tape mascot (nastro = ribbon in Italian); the curl is the "psy". Built only from semicircles, so it
stays crisp from 16 px to 512 px and has no outline-vs-fill ambiguity.

## Construction

- Canvas 128 x 128. The mark is 102 units tall, centred in the box by its bounding box.
- One stroke of width **W = 16** (cap radius 8) made of semicircles about two centres **D = 14** apart
  (half the spiral pitch): the hook starts at the inner end, a lower half-circle of radius 1.5 D, an upper
  half-circle of radius 2.5 D that ends on the left tangent, then the straight stem with a round end.
- Stroke : gap in the curl is about 16 : 12, which keeps the hook open at 16 px.
- The outline is exported as filled paths (all subpaths counter-clockwise), no strokes, so it survives any
  converter. Source of truth: `design/tools/brand.py` (`D`, `W`, `H`).

## Colours

| Role | Hex |
|---|---|
| Violet (gradient start, top left) | `#7B5CFF` |
| Pink (gradient end, bottom right) | `#FF5CA8` |
| App icon background | `#6F4BFF` to `#FF5CA8`, diagonal |
| Ink (wordmark on light) | `#1B1530` |
| White (mark on the icon, wordmark on dark) | `#FFFFFF` |
| Android adaptive background, solid fallback | `#B754D4` |

The mark follows the app's dynamic colour: on a themed or monochrome surface use `psytify-mark-mono.svg`
(`currentColor`).

## Files

| File | Use |
|---|---|
| `psytify-mark.svg` | the mark, full colour |
| `psytify-mark-mono.svg` | one colour, `fill="currentColor"`: tray, notifications, themed icons |
| `psytify-wordmark.svg` | mark + "Psytify" in ink, for light backgrounds |
| `psytify-wordmark-light.svg` | same with white text, for dark backgrounds |
| `psytify-icon.svg` | square app icon (rounded, gradient, white mark); copied to `design/assets/psytify.svg` |
| `psytify-icon-foreground.svg` + `psytify-icon-background.svg` | Android adaptive icon, 108 x 108; the mark fits inside the 66 dp safe circle (max radius 32.5 of 33); background solid fallback `#B754D4` |

The wordmark text is Inter SemiBold (SIL OFL, `design/assets/fonts/Inter-SemiBold.ttf`) converted to paths,
tracking -1.2 %, with open pair spacing on `yt`, `ti`, `if` and `fy` so the arms and crossbars never touch. Nothing in the files depends on an installed font.

## Minimum sizes and clear space

- Mark alone: 16 px (use the icon or the mono mark below 24 px). Wordmark: 96 px wide, with the mark at least 20 px tall.
- Clear space around the mark and the wordmark: the stroke width x 1.5 (one quarter of the mark's height).
- Android adaptive foreground: nothing outside the central 66 of 108.

## Do

- Use the gradient only on the mark itself, left to right / top to bottom as in the files.
- Use white on the gradient tile, ink or white for the wordmark text depending on the background.
- Use `psytify-mark-mono.svg` where a single colour is required.

## Don't

- Do not rotate, skew, outline, add shadows, glow or a second gradient.
- Do not recolour the gradient or put the gradient mark on a violet or pink background.
- Do not redraw the curl with a different stroke, close the hook or add a play triangle or a note.
- Do not set the wordmark in another font.
