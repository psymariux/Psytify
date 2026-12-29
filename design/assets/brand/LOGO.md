# Psytify logo

The mark is **Kaki** (decision D-059, owner request 2026-12-29): the persimmon the house world is named after, in
headphones, with its eyes shut, listening. It replaces R3 Kiku (headphones, a ribbon fringe and one closed eye, D-018),
kept in `directions/r3-kiku/` with the old DJ; the lava-lamp P is in `directions/lava-lamp-p/`, the other explored
directions in `directions/A` to `D`.

## Concept

A fuyu persimmon, wide and square-shouldered, wearing its calyx and a pair of headphones in urushi red. Its face is two
closed lids, each a deep arc with one lash winged outwards (the eye of the old mark), and a small smile. Drawn for
«Meridiana» (D-057): flat colour, a lower lip and one hard shadow, no gradient and no glow.

## The drawings

Everything comes from shapes in `design/tools/kaki.py`, on a 128 canvas, filled paths only (no strokes, fonts or
filters).

- **Mark** (one colour): three layers that do not touch, so joined they are the mono file, and the opening animation
  draws them one after the other: the headphones, the fruit with its face cut out, the calyx.
- **Small drawing** (16 to 31 px): heavier band and cups, bolder lids, no mouth; the calyx is only its stalk, which is
  what stays legible at that size.
- **Colour** (`psytify-mark-color.svg`): the whole character, for where the brand is shown in colour.
- **App icon**: the tile *is* the fruit, rounded at 29 of 128, with the calyx on top and the headphones holding its
  sides. From 16 to 32 px a plainer tile (no band, no mouth, bolder lids).
- **Android adaptive** (108 x 108): a kaki ground, and the face and headphones in colour inside the 66 dp safe circle;
  the themed icon is the mono mark.
- **Wordmark**: "Psytify" in Gabarito Black with its kerning, outlined, the dot of the "i" a small persimmon, set to the
  right of the mono mark.
- **The DJ** (`design/tools/dj.py`): the same character with floating paws and feet, on a hard shadow and with a lacquer
  rim that keeps it apart from a ground of its own colour. Two poses, listening and speaking, in one box so that it does
  not move when it starts to talk.

## Colours

Only those of `design/src/identity/world.rs`.

| Role | Hex | From |
|---|---|---|
| Fruit | `#F87A3A` | Kaki, ground |
| Lip and shadow on the fruit | `#D0531B` | Kaki, shade |
| Headphones, rim of the DJ | `#821B05` | Kaki, mark |
| Lip of the cups | `#4E1804` | Kaki, deep |
| Face | `#1E0A03` | Kaki, ink |
| Calyx, and its light | `#39792A`, `#7CCA6B` | Foglia, accent and ground |
| Cheeks | `#F590A8` | Rosa, ground |
| Mono mark and wordmark, on dark / on light | `#F6EFE6` / `#201713` | text by night / by day |
| Persimmon on the "i", on dark / on light | `#FF8C56` / `#C84400` | Kaki, glow / accent |

The mono files use `currentColor`. The Android monochrome layer and status bar vector are painted `#F6EFE6` and white:
the system only reads their alpha.

## Files (`design/assets/brand/`)

| File | Use |
|---|---|
| `psytify-mark.svg` | the mark in three layers, `#F6EFE6`, for dark grounds |
| `psytify-mark-small.svg` | the small drawing, `#F6EFE6`, 16 to 31 px on dark |
| `psytify-mark-mono.svg`, `psytify-mark-mono-small.svg` | one path, `currentColor`: in the app, tray, notifications, themed and light surfaces; the first is also Android's `SimpIcons.PsytifyMark` |
| `psytify-mark-color.svg` | Kaki in full colour |
| `psytify-face.svg` | face and headphones without the fruit (Android adaptive foreground) |
| `psytify-wordmark.svg`, `psytify-wordmark-on-dark.svg` | mark and name, for light and for dark grounds |
| `psytify-icon.svg`, `psytify-icon-small.svg`, `psytify-icon-square.svg` | the app icon; `design/assets/psytify.svg` is the first, the square one is iOS's |
| `psytify-icon-foreground.svg`, `-background.svg`, `-monochrome.svg` | Android adaptive icon |
| `psytify-dj-listening.png`, `psytify-dj-speaking.png`, `psytify-dj-icon.png` | the DJ |

The README banner (`docs/assets/banner.svg`) comes from `design/tools/banner.py`.

## Regenerate

```bash
uv run --no-project --with skia-pathops --with fonttools --with uharfbuzz python design/tools/kaki.py   # the drawings
uv run --no-project --with skia-pathops --with pillow --with numpy python design/tools/dj.py            # the DJ
python3 -I design/tools/brand.py            # derived SVGs, psytify.svg, icons/ (ico, png, tray)
python3 -I design/tools/launcher.py         # Android launcher, status bar and splash
python3 -I design/tools/ios_icon.py         # iOS app icon
python3 -I design/tools/icons.py --mark-only # PsytifyMark.kt and PsytifyWord.kt
```

`kaki.py` prints the crop of the word (`WORD_VIEW`). If it changes, change it in `desktop/src/md/brand.rs`,
`design/tools/icons.py` and `android-app/.../ui/Intro.kt` too. `brand.py` and `launcher.py` rasterise with
`rsvg-convert`, else with Node and Playwright (`design/tools/rasterize.js`).

## Minimum sizes and clear space

- Full mark: 32 px. From 16 to 31 px the small drawing. Below 16 px the mark is not used.
- Wordmark: 120 px wide.
- Clear space: the width of one ear cup (about a fifth of the mark's width) on every side.
- App icon: never below 16 px; 16 to 24 use the small icon (in the tray, everything below 32).
- Android adaptive layers: nothing outside the central 66 of 108 dp.

## Do

- In the app, use the mono mark in the text colour. The colour drawings are for the icon, the DJ, the README and pages
  about the project.
- Put the app icon on its own tile; on other surfaces use the mark or the wordmark.

## Don't

- Do not recolour the colour drawing, or add gradients, glows or a second shadow.
- Do not open the eyes, or rotate, skew or stretch the mark (the DJ's poses may lean; the mark does not).
- Do not set the wordmark in another font.
- Do not use Kiku or the lava-lamp P anywhere.

## Desktop app icon and tray

- Windows: `design/assets/icons/psytify.ico` is embedded in the executable as icon resource 1 (`desktop/build.rs`,
  `desktop/psytify.rc`); GPUI loads it for the window and the taskbar, Explorer shows it for the file.
- Linux: the desktop entry, the release archive (`install.sh`), the Arch package and the Void template use
  `design/assets/psytify.svg` and `design/assets/icons/psytify-256.png`.
- Tray (Linux and Windows): `design/assets/icons/tray/psytify-{16,20,22,24,32,40,48,64}.png`, written by `brand.py`.
