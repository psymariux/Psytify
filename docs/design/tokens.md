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

### Desktop: light and worlds (D-057)

`identity::world`. A `World` is ten colours tuned by hand; `World::planes(Light)` gives what things are made of, and
`World::scheme(Light)` the Material roles every component reads (`theme::md::{scheme, planes}`). All wired; every pair of
text and ground is tested at 4.5:1 or more, in every world and light.

| Plane | Day | Night | Black (OLED) | What it is |
|---|---|---|---|---|
| room | `#EAE6DE` | `#110D0C` | `#000000` | what fills the window |
| slab | `#FEFDFA` | `#27211E` | `#1A1512` | sidebar, lists, cards, player bar |
| raised | `#F5F0EA` | `#362F2B` | `#2A231F` | a step above a slab |
| lip | `#D9D1C7` | `#080605` | `#000000` | the lower edge of a slab |
| shadow | `#D6CEC3` | `#040303` | `#000000` | the one hard shadow |
| text | `#201713` | `#F6EFE6` | `#F6EFE6` | text |
| soft | `#66584C` | `#BCB1A4` | `#BCB1A4` | second text, never a grey |
| rest | `#99897B` | `#877A70` | `#877A70` | the part of a song still to play |

| World | `ground` | `accent` (day) | `glow` (night) | | World | `ground` | `accent` (day) | `glow` (night) |
|---|---|---|---|---|---|---|---|---|
| Kaki (house) | `#F87A3A` | `#C84400` | `#FF8C56` | | Blu | `#839EF4` | `#3D55CF` | `#A6BAFA` |
| Oro | `#F7C041` | `#9C5600` | `#FAC54F` | | Cielo | `#63B5F2` | `#006CAA` | `#83C8FD` |
| Mattone | `#EA6B5E` | `#C02C26` | `#FA9184` | | Laguna | `#4CC3B4` | `#0F7369` | `#67D7C8` |
| Rosa | `#F590A8` | `#C32A61` | `#FCA2B7` | | Foglia | `#7CCA6B` | `#39792A` | `#92DA82` |
| Glicine | `#BE98E9` | `#803DBB` | `#D1B0F8` | | Sabbia | `#E4D3B2` | `#C84400` | `#EFE0C4` |

`Light::Full` is the full screen, and whatever is lit on a quiet window: the world's `ground` fills it and its `ink`
writes on it.

### Desktop: lacquer (D-057)

`identity::lacquer`, in dp, all wired. Corners: `SLAB 22`, `CARD 16`, `KEY 14`, `ROW 12`, `SLEEVE 4`. `LIP 4`, pressed `1`.
Shadow: `THROW_SLAB 8`, `THROW_CARD 6`, `THROW_KEY 5`, falling `LEAN 0.72` of that. `GAP 14` between slabs. Display face
Gabarito: `POSTER 124/106`, `PAGE 40/44`, `SECTION 24/30`, `CARD_TITLE 19/24`, `SUNG 40/46`, `SUNG_PANEL 23/30`.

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

## Where each platform reads them

| Platform | Colours | Type | Shape, space, motion |
|---|---|---|---|
| Desktop | `identity::world` through `theme::md` | Gabarito and Geist, `lacquer::DISPLAYS` and `identity::typography` | `identity::{lacquer, space}`, `tokens::{size, motion}` |
| Phones | `identity::palette` through `identity::scheme`, generated by `mobile/gen` | Geist | `m3` |

## Remaining inconsistencies

1. The phones still draw the palette of D-011; Meridiana is a desktop direction for now.
2. `tokens::color` keeps older names that `theme::col` maps to the roles of the current world.
3. Older design documents in this folder are superseded but still present (Constitution, section 14).
