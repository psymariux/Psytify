# Design tokens

Canonical values come from the [Design Constitution](PSYTIFY_DESIGN_CONSTITUTION.md). Code lives in `design/src/identity/` (crate `psytify-design`). **Status** is stated honestly: *Defined* means the value exists in code and is tested; *Wired* means a running screen reads it.

## Colour

| Token | Hex | Rust | Status |
|---|---|---|---|
| background | `#0B0B0C` | `identity::palette::BACKGROUND` | Wired (via `identity::scheme`) |
| surface | `#151517` | `identity::palette::SURFACE` | Wired (via `identity::scheme`) |
| surface-elevated | `#252528` | `identity::palette::SURFACE_ELEVATED` | Wired (via `identity::scheme`) |
| text-primary | `#EAE9E6` | `identity::palette::TEXT_PRIMARY` | Wired (via `identity::scheme`) |
| text-secondary | `#929296` | `identity::palette::TEXT_SECONDARY` | Wired (via `identity::scheme`) |
| border | `#343438` | `identity::palette::BORDER` | Wired (via `identity::scheme`) |
| accent-warm | `#FF8552` | `identity::palette::ACCENT_WARM` | Wired (via `identity::scheme`) |

Tests: text-primary and text-secondary reach 4.5:1 on background, surface and surface-elevated; accent-warm reaches 4.5:1 on all three; surfaces step up in luminance. `border` is a decorative hairline and is not claimed to meet 3:1.

### Desktop planes (D-053)

| Token | Hex | Rust | Status |
|---|---|---|---|
| room | `#0E0E10` (AMOLED `#000000`) | `identity::palette::ROOM` | Wired: the window behind the sheets, the title bar and the player bar (`theme::md::room`) |
| sheet | `#18181B` | `identity::palette::SHEET` | Wired: the page (`theme::md::sheet`; D-055) |
| raised | `#202024` | `identity::palette::RAISED` | Wired: a track row under the pointer (D-055) |
| sheet-amoled | `#0A0A0B` | `identity::palette::SHEET_AMOLED` | Wired: the same planes in the AMOLED style |

A cover's deep shade for a card or a page wash is computed by `md::swatches::card` (`text-primary` at 10:1 at least).

## Intensity

`identity::Intensity` (Quiet, Balanced, Expressive) and `identity::Surface` (surface to default intensity, with `capped`). Defined, tested.

## Typography

| Role | Family | Size (px) | Weight | Rust |
|---|---|---|---|---|
| display | Geist | 32-40 (36) | 600 | `typography::DISPLAY` |
| page-title | Geist | 25-28 (26) | 600 | `typography::PAGE_TITLE` |
| section-title | Geist | 18-20 (18) | 600 | `typography::SECTION_TITLE` |
| track-title | Geist | 14-15 (14) | 500 | `typography::TRACK_TITLE` |
| body | Geist | 14 | 400 | `typography::BODY` |
| secondary-body | Geist | 12-13 (13) | 400 | `typography::SECONDARY_BODY` |
| metadata | Geist (D-050; was Geist Mono) | 11-13 (12) | 400 | `typography::METADATA` |
| numeric | Geist Mono; tabular Geist on desktop (D-053) | 11-13 (12) | 400 | `typography::NUMERIC` |
| japanese-fallback | Noto Sans JP | role's size | role's weight | `typography::JAPANESE_FALLBACK` |

Roles Defined, with a line height each (D-013). **Fonts Wired** (D-012): Geist 400/500/600 and Geist Mono 400 are bundled and every screen on desktop and Android draws with them, through the older `m3::type_` scale and `theme::TypeStyle` (checked in a desktop `--gallery` screenshot on 2026-12-08; Android not built here). The identity roles are read, with their line heights, by the migrated components through `theme::IdText::id_type` (Button, filter tag, track and list rows, album tile, status note); every other screen still uses the older scales. Noto Sans JP is not bundled: Japanese text uses the system fallback.

Lyric sizes (older `tokens::type_` scale, drawn in Geist): `LYRIC_PANEL` 20 / 28 (the *Testo* tab), `LYRIC_FULL` 28 / 36 (the desktop full-screen stage, D-055) and `LYRIC_STAGE` 40 / 48 (the stage's «Testo più grande», D-023). Read by `LyricsView` on desktop; seen in Xvfb screenshots of the stage at 1440x900 and 1000x700 (2026-12-09). Android keeps its phone sizes (`TYPE_LYRIC` 22 / 30 for the full-screen lyrics, the page title 26 / 32 when enlarged).

Colour status: the palette reaches every screen through `identity::scheme::SCHEME`, the default accent `psytify` (D-011), seen in a desktop `--gallery` screenshot on 2026-12-08. Screens still read Material role names, not the palette constants directly.

## Motion

`identity::motion`: micro 100-140 (120), hover 140-180 (160), component 180-240 (210), panel 240-320 (280), page 280-380 (330), artwork 350-500 (420) ms. `Timing::resolve` and `default_for` return 0 under reduced motion. Defined, tested. The desktop reads `tokens::motion` instead.

Desktop motion (D-054), `tokens::motion`: hover 110, fast 120, base 160, panel 200, lift 240, lyrics 280, glide 300, enter 360, track 420 ms, all ease-out; `ENTER_RISE_AP` 14, `COVER_ZOOM` 6 %. Every duration is 0 under reduced motion. **Wired** and seen in headless Weston frames (2026-12-24): lift in album tiles, glide in the sidebar, enter in pages and turned carousels, track in the player, the side panel and the DJ.

Opening animation (D-025): `identity::intro::{DESKTOP, PHONE}` (`Timeline`: the spans of the band, fringe, eye and wordmark, the hold and wait, the glide and veil, the quick skip, the reduced-motion hold and fade). **Wired**: the desktop's `app/intro.rs` reads `DESKTOP` and the generated `PsytifyIntro` (phone values) is read by `ui/Intro.kt`; seen in desktop Xvfb frames and Android Robolectric renders (2026-12-10), not on a device.

## Spacing, sizing, radii, borders (D-013)

| Group | Tokens | Rust | Status |
|---|---|---|---|
| Radii | `NONE 0`, `XS 2`, `S 4`, `M 8`, `ROUND` | `identity::shape` | Defined, tested. **Wired** in Button, IconButton, filter tag (Chip), track and list rows, album tile, Cover, note on desktop (gallery screenshot, 2026-12-08). Also **Wired** in the shell (flat planes, no rounded panels, no gutters), sidebar navigation items, library rows and header buttons, page headers and section headings (desktop screenshots of Home, album, artist, library, player, settings, 2026-12-08). Menus, dialogs and the player bar controls still use `m3::shape` |
| Soft radii (D-017) | `SOFT 10`, `TILE 16`, `HERO 20`, `PILL` (= `ROUND`) | `identity::shape` | Defined, tested. **Wired** on desktop: `PILL` in Button, the Home search field, the capsule and the soft navigation item; `TILE` in AlbumTile covers and *Riprendi*; `HERO` in the Home feature cover and the stage cover; `SOFT` in sidebar library art, *Dopo* and the capsule cover (screenshots of Home, album, library, settings and the narrow window, 2026-12-08). IconButton is round. Also **Wired** on the other desktop pages (screenshots at 1440x900, 2026-12-08): `HERO` in the album, artist, playlist and liked-songs hero heads (`PageHeader::hero`); `PILL` in the search and panel filter pills (`Chip::pill`, `Tabs::pills`) and the Settings choices (`Select::pill`); `TILE` in the Settings category rows; `SOFT` in the soft track and list rows (`TrackRow::soft`, `ListRow::soft`: hover fill, focus ring and cover) and the lyrics head cover. Not on Android |
| Hairline | `HAIRLINE 1` device px, whole pixels, `border` | `identity::shape::HAIRLINE`, `theme::hairline` | Defined, tested. **Wired** in Separator (1 px at scale 1), button and tag borders, row rules, the shell hairlines (sidebar, player strip, docked panel) and the page-header and section rules (screenshots, 2026-12-08) |
| Focus ring | `FOCUS_W 2`, `FOCUS_GAP 2`, accent, outset on controls, inset on rows | `identity::shape`, `md::shape::{focus_ring, static_ring, inset_ring}` | Defined. **Wired** in Button, IconButton, Chip, AlbumTile (outset), track, list, queue, person, source and shortcut rows (inset), Slider and Card. Seen in the gallery "focused" cells; not yet seen on a live keyboard-focus screenshot |
| Spacing | `S1..S8` 4, 8, 12, 16, 24, 32, 48, 64 | `identity::space` | Defined, tested. Not read by screens yet (components still read `tokens::space`) |
| Grid | 12 columns, 24 dp gutter, margins 32 / 24 | `identity::space`, `tokens::size::FRAME_MARGIN*` | Defined. **Partly wired**: the page head puts the art in the first third (four of twelve columns, 24 dp gutter) and the text in the rest; the rows below do not sit on a column grid yet (album and artist screenshots, 2026-12-08) |
| Rows and controls | `ROW 52`, `ROW_COMPACT 44`, `CONTROL 36`, `CONTROL_LARGE 44`, `ICON 18`, `ICON_SMALL 16` | `identity::space` | Defined, tested. **Wired** in Button, IconButton, TrackRow, ListRow; `md::ROW_H` is `ROW` |
| Line heights | see the typography table | `identity::typography::Role::line` | Defined, tested. **Wired** through `theme::IdText::id_type` in the components above |
| Motion extras | `ENTER_RISE 6`, `STAGGER_MS 40`, `FAST_OUT_SLOW_IN` | `identity::motion` | Defined. Not wired (the desktop still uses `tokens::motion`) |

## Mapping: documentation, code, application

| Concern | Documentation | Rust token | Reaches the screen through | Matches? |
|---|---|---|---|---|
| Palette | this file | `identity::palette` | not wired | No (app uses M3 scheme from seed `#8ECAE6`, optionally from the cover) |
| Type | this file | `identity::typography` | not wired | No (Poppins, Space Mono, Inter, Departure Mono) |
| Motion | this file | `identity::motion` | not wired | No (`m3::motion`) |
| Intensity | this file | `identity::intensity` | not wired | No (concept new to code) |
| Android | this file | none yet | `mobile/gen/src/m3.rs` generates `PsytifyM3.kt` from `m3` | Generator must be extended to `identity` |
| Desktop bridge | this file | `identity::{shape, space, typography}` | `desktop/src/theme.rs` (`r`, `hairline`, `IdText::id_type`; `col`, `material`, `install_fonts`) | Partly: the components of D-013 read it; the rest still read `tokens` and `m3` |

## Remaining inconsistencies (verified in the code)

1. The default app scheme is generated from seed `#8ECAE6` and by default from the playing cover (`m3::scheme`, accent option "Dalla copertina"). The Constitution forbids artwork recolouring the whole interface.
2. `m3::glass` implements a "Liquid Glass" style (translucent panes over the cover). The Constitution rejects glass for its own sake.
3. Fonts are Poppins and Space Mono (M3) plus Inter and Departure Mono (legacy pixel). Target is Geist and Noto Sans JP.
4. Legacy pixel modules (`tokens`, `sprite`, `scale`) and `theme::material()` still map the old lime palette to M3 roles.
5. Settings offers eight accent seeds (`m3::accent`); the default must become `accent-warm`.
6. README "Design" describes the previous direction (Material 3, cover colours).
7. Older design documents in this folder are superseded but still present.
8. Outside `theme.rs`, only two files build colours directly (`desktop/src/md/tint.rs`, `desktop/src/md/tap.rs`); both to be routed through tokens.
