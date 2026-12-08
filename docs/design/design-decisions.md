# Design decisions

Newest last. Format: date, decision, reason, alternatives. Changing the Constitution requires an entry here first.

## D-001 (2026-12-08) Identity: Contemporary Japanese Music Design
Quiet interface, expressive music, original identity; three permanent intensity levels. Reason: owner's creative direction (`restyle-directive.md`). Replaces the Material 3 cover-tinted direction and the retired pixel direction.

## D-002 (2026-12-08) Canonical palette
`#0B0B0C #151517 #252528 #EAE9E6 #929296 #343438 #B5A08A`. Reason: owner-approved starting palette; contrast verified in tests. Not to be changed casually.
Rejected for now: retiring the accent in favour of vermilion as a second loud colour (my earlier proposal in the master plan). It conflicts with "the warm accent must remain restrained". A "playing" signal, if needed, is designed inside the palette first; any new colour needs its own entry.

## D-003 (2026-12-08) Typography: Geist Sans + Geist Mono, Noto Sans JP fallback
Candidates if Geist fails the checks: Manrope, Plus Jakarta Sans. Fonts are not bundled yet; the checks run in phase 1.

## D-004 (2026-12-08) Icons: Lucide
Alternatives Iconoir, Phosphor.

## D-005 (2026-12-08) Everything native GPUI, except possibly the 3D avatar
If in-GPUI 3D is unstable the avatar is rendered or composited outside GPUI (baked clips first). Reason: GPUI has no native 3D path today.

## D-006 (2026-12-08) Android follows the same identity
Tokens are shared through the design crate and generated for Kotlin (`mobile/gen`). The generator is extended to `identity` in phase 1.

## D-007 (2026-12-08) Conversational Companion is optional and server-side
TypeScript service with the official Anthropic SDK behind `/v1/companion/`, off by default, no key in any client.

## D-008 (2026-12-08) Design loop
Generator and evaluator iterate on signature screens, at most 8 rounds each, based on Anthropic's loop engineering guidance.

## D-009 (2026-12-08) Documentation language
Project documentation is in English (README convention); conversation with the owner is in Italian.

## D-010 (2026-12-08) Tokens before screens
`design/src/identity` is added as plain data with tests. Screens migrate in phases; nothing is called implemented until a screen reads it (`tokens.md`, Status column).

## D-011 (2026-12-08) Identity scheme replaces the generated dark scheme by default
`identity::scheme::SCHEME` maps the canonical palette onto every Material 3 role by hand (no tonal generation), and ships as the first accent, `psytify`, which is now the default on desktop and Android. Cover-tinted colour stays available as an opt-in choice. Reason: the generated schemes drifted from the palette (blue seed, saturated containers); a hand map keeps the Quiet surfaces exact. Reviewed by two proposers and a judge; the judge's fix (`inverse_primary #64584C`, so it reads on the light inverse surface) is in. Alternatives: generate from seed `#B5A08A` (rejected: tonal palettes add hue the identity does not have).

## D-012 (2026-12-08) Geist bundled; Poppins and Space Mono retired from the UI
Geist 400/500/600 and Geist Mono 400 (SIL OFL 1.1, `Geist-OFL.txt`) replace Poppins and Space Mono in every type role on desktop and Android. Real weights are used (GPUI does not synthesise bold, so 600 maps to Geist SemiBold). Pixel-era caption roles render in Geist Mono at their own size; pixel display roles render in Geist SemiBold at 70 %. Noto Sans JP is not bundled (9.6 MB): Japanese text uses the system fallback (Noto CJK on Linux, the system font on Windows and Android). The Poppins and Space Mono files stay in the repository until no build reads them.

## D-013 (2026-12-08) Shape, line, space and component geometry for Quiet and Balanced surfaces
The Material 3 pill is the generic signature of the previous direction (Constitution sections 1 and 10). Replaced by Swiss discipline: flat planes, one hairline, a short radius scale, a visible focus ring.

- **Radii** (`identity::shape`): `NONE 0`, `XS 2` (artwork at every size), `S 4` (buttons, icon buttons, filter tags, fields, navigation items), `M 8` (menus, dialogs, tooltips), `ROUND` (a circle). Circles stay only for avatars and artist photos, the transport play disc, the toggle track, the slider thumb, swatches and status dots.
- **Hairline**: one divider weight, `HAIRLINE`, snapped to whole device pixels (at least one), colour `border #343438`. The art pixel (2 px at scale 1) is no longer a line weight.
- **Focus ring**: `FOCUS_W 2` dp in the accent, `FOCUS_GAP 2` dp outset on controls (a circle around the play disc), inset on rows and navigation items, keyboard only. Replaces the `PURE_WHITE` ring (Constitution section 3: accent = focus; section 11: visible focus).
- **Space and sizes** (`identity::space`): 4 dp scale `S1..S8` (4 to 64), 12-column grid with 24 dp gutters, `ROW 52` (track row with cover), `ROW_COMPACT 44` (no cover, sidebar, ledgers), `CONTROL 36`, `CONTROL_LARGE 44`, `ICON 18`, `ICON_SMALL 16`.
- **Line heights** (`identity::typography::Role::line`): display 36/42, page-title 26/32, section-title 18/24, track-title 14/20, body 14/20, secondary-body 13/18, metadata 11/14, numeric 12/16.
- **Motion** (`identity::motion`): the timings stay; added `ENTER_RISE 6` dp, `STAGGER_MS 40` and the one easing curve `FAST_OUT_SLOW_IN`.
- **Primary button fill** is `text-primary`, not the accent. **Playing** is signalled by accent equaliser bars in the index slot (the title stays `text-primary`), so it is a shape, not colour alone. **Errors** are quiet: a mono kicker with a 6 dp `error` square, a sentence in `text-secondary`, one action; no red paragraphs. The pink `m3::color::FAVORITE` is outside the palette and leaves list rows.
- **Surfaces** (applied by the shell in a later step): window, titlebar, sidebar, page `background`; player strip and side panels `surface`; menus, dialogs and tooltips `surface-elevated` plus hairline.

Alternatives rejected: keeping the M3 pill (generic, Constitution section 10); a 1 AP (2 px) divider (heavier than the type it separates); radius 12 on panels (floating rounded panels are the M3 desktop look).
Status: tokens Defined and tested; wired in the desktop components of step 3 of phase 3 (buttons, icon buttons, filter tags, track and list rows, album tiles, status notes, separators). The shell, headers and the remaining screens follow in later steps; Android follows the desktop (generator extension pending).

## D-014 (2026-12-08) Glass style removed
The Liquid Glass style is removed on desktop and Android; the styles are Material (default) and AMOLED. A stored `liquid-glass` value reads as Material. Reason: the Constitution allows glass only where it serves a purpose, and the style applied it to every surface. Owner decision.

## D-015 (2026-12-08) Artwork colour only on Expressive surfaces
The "Dalla copertina" accent is removed from Settings on desktop and Android; a stored `cover` accent reads as `psytify`. Artwork colour is followed only by the stage and expanded player, never by the shell, lists or settings. Reason: Quiet surfaces stay neutral; music brings the colour where listening happens. Owner decision.
