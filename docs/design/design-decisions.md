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
- **Primary button fill** is `text-primary`, not the accent. **Playing** is signalled by accent equaliser bars in the index slot (the title stays `text-primary`), so it is a shape, not colour alone. **Errors** are quiet: a mono kicker with a 6 dp `error` square, a sentence in `text-secondary`, one action; no red paragraphs. The pink `m3::color::FAVORITE` is outside the palette and leaves list rows. The token is now removed from `design` and the generated Android tokens: the heart is `text-primary` on both apps, filled when liked and outlined when not.
- **Surfaces** (applied by the shell in a later step): window, titlebar, sidebar, page `background`; player strip and side panels `surface`; menus, dialogs and tooltips `surface-elevated` plus hairline.

Alternatives rejected: keeping the M3 pill (generic, Constitution section 10); a 1 AP (2 px) divider (heavier than the type it separates); radius 12 on panels (floating rounded panels are the M3 desktop look).
Status: tokens Defined and tested; wired in the desktop components of step 3 of phase 3 (buttons, icon buttons, filter tags, track and list rows, album tiles, status notes, separators). The shell, headers and the remaining screens follow in later steps; Android follows the desktop (generator extension pending).

## D-014 (2026-12-08) Glass style removed
The Liquid Glass style is removed on desktop and Android; the styles are Material (default) and AMOLED. A stored `liquid-glass` value reads as Material. Reason: the Constitution allows glass only where it serves a purpose, and the style applied it to every surface. Owner decision.

## D-015 (2026-12-08) Artwork colour only on Expressive surfaces
The "Dalla copertina" accent is removed from Settings on desktop and Android; a stored `cover` accent reads as `psytify`. Artwork colour is followed only by the stage and expanded player, never by the shell, lists or settings. Reason: Quiet surfaces stay neutral; music brings the colour where listening happens. Owner decision.

## D-016 (2026-12-08) Desktop player: the Now deck and the obi capsule (draft)
The full-width player strip under the page is removed on desktop (owner direction). Android is unchanged.

- **Placement**: the player is the right-hand deck, the *In riproduzione* panel, opened by the shell with the first track (or a restored queue). When the window cannot dock it beside a 560 dp page, the deck steps away and a floating capsule is the player; it comes back when the window is wide again. A deck the user closed or switched (Q, T, the cover) stays as the user left it. The capsule also shows whenever the deck is not on screen (queue or lyrics tab, panel closed): at most 760 dp wide, centred under the page with 16 dp insets, 64 dp tall.
- **Hierarchy**: one big thing per surface. In the deck, the square cover (the clip in the same slot) and the page-title-size track title; the 56 dp play disc; everything else small (mono meta, 2 dp seek line, a neutral volume line). In the capsule, the 40 dp disc; cover 50 dp; secondary buttons 28 dp; the seek line is the hairline on the capsule's top edge.
- **Obi accents** (goth / visual-kei catalogue culture, Balanced player surfaces only): a vertical obi band on the cover's left edge with the catalogue number set vertically in Geist Mono (`PSY-3183`, the hyphen a short level rule so it never reads as an I); a mono catalogue line `PSY-3183 · 01/09` (catalogue number from the track id, place in the queue); a double rule (the outer hairline plus an inner hairline 3 dp in) on the capsule and the deck edge; `window` black planes; corners 0 to 2 dp; a strong white title. The accent appears only on the play state: the band is lit while playing and neutral when paused. No anime motifs, no decorative Japanese: Noto Sans JP is not bundled (D-012), so no Japanese glyphs are drawn by the player. Forms, Settings and lists do not take these accents.
- **Surfaces**: deck and capsule on `window` (`#0B0B0C`), replacing `surface` for the player in D-013.

Alternatives: (B) the capsule alone at every width (rejected: the cover is small everywhere and the window loses its one big image; scored 4.22 against 4.33); (C) the player at the foot of the sidebar (not prototyped: the sidebar is 280 dp and collapses to a rail, so the transport would have to change shape with it).
Status: implemented on desktop (`desktop/src/app/obi.rs`, `player_bar.rs`, `now_panel.rs`, the shell in `mod.rs`); checked in screenshots at 1440x900 and 1100x800. Keyboard focus on the new controls was not visually checked. The placement (deck, capsule) stands; the obi accents, double rules and corners are superseded by D-017.

## D-017 (2026-12-08) Moonlit: soft shapes and cover light on desktop
Owner direction, 2026-12-08. The desktop moves from the flat editorial look to a calmer, night-lit one: fewer things, no boxes, organic light. It supersedes the obi accents of D-016 (band, vertical catalogue number, double rules, 0 to 2 dp corners) and the hairline-heavy parts of D-013 (ledger and section hairlines, numbered `0N —` headings on the Home, boxed sidebar rows). It amends D-015: cover light may glow around the player stage and faintly behind the Home, never on Quiet surfaces. Palette and fonts are unchanged (D-002, D-003).

- **Radii** (`identity::shape`): added `SOFT 10` (small rounded art: sidebar library, *Dopo*, the capsule cover), `TILE 16` (album tiles, *Riprendi*), `HERO 20` (the Home feature cover and the stage cover) and `PILL` (= `ROUND`; buttons, the search field, the capsule). Buttons are pills, icon buttons are round. `XS` stays for small artwork in dense rows; `S` and `M` stay for fields, menus, dialogs and tooltips.
- **Home**: the newest release is a hero (cover at `HERO` with a soft shadow, a display title that may overlap the cover's edge, mono kicker and meta, a pill *Riproduci* and round icon buttons); *Riprendi* is one row of two to four large tiles with mono meta and a thin progress line; the shelves follow under plain section titles. The ledger, the numbered headings and the hairlines are gone; every action stays reachable (play, open, save, like, menus, show all, A–Z, keyboard).
- **Stage** (the Now deck): frameless on the window; the cover at `HERO` with a coloured halo from the artwork theme, framed by a thin pointed arch with a crescent at its apex (drawn with paths, fading out downwards); the title at page-title size, artist, mono meta; a sine-wave seek line for the played part (static under reduced motion), flat for the rest, with a round thumb; round transport around a 56 dp disc with a soft glow; *Dopo* as one row. A soft curved line may separate page and stage. Room is left near the stage for the Companion; nothing is drawn there.
- **Cover light**: large blurred pools behind the stage (the cover's light vibrant swatch at low opacity, its deep swatch lifted to a mid brightness for the warm light), spilling faintly into the Home only. Pages other than the Home keep their opaque `background` plane, so Settings, forms and dialogs never sit on it. Text stays on dark planes at AA contrast.
- **Capsule**: a soft pill (radius half its height) on `surface` with a faint cover-coloured glow; no rules.
- **Sidebar**: lighter; navigation as icon plus label with no fill at rest and an accent dot for the open page; *La tua libreria* as a short list of about six rows (small `SOFT` covers, names only, scrollable) and a *Tutta la libreria* link; the kind chips show only while filtering; search and filters stay reachable.

Alternatives: keeping D-016's obi on the stage (rejected by the owner: too catalogue-like next to the soft Home); a full-window cover gradient (rejected: recolours Quiet surfaces, D-015).
Status: implemented on desktop (Home, sidebar, Now deck, capsule, shell light; `components` tile, button, icon button, progress wave, navigation item); checked in screenshots at 1440x900 and 1000x760 against the concept. Keyboard focus on the new controls and the light theme were not visually checked. Android was unchanged at that point. Since then the other desktop pages follow too (album, artist, playlist and liked songs with a hero head; search, library and settings with plain titles, filter pills, soft rows without hairlines and pill choices; the queue and lyrics heads without rules), and on pages with an opaque plane the stage light now rises out of that plane instead of ending in a straight line; checked in screenshots at 1440x900 only. Profile, news, friends, downloads and jam now follow too (plain titles and headings, soft rows and cards, a live kicker instead of badges), as do the equaliser (pill tracks, round thumbs) and the queue rows (42 dp covers at `SOFT`); checked in screenshots at 1440x900 and 1100x800. Keyboard focus was then checked by walking real Tab presses through the album, sound settings and friends pages at 1100x800: rings show on pill and round buttons, rows, the band sliders, switches and selects. There is no light theme on desktop (only the Material and AMOLED styles), so none was checked; AMOLED was not shot. Android now follows: the generated Kotlin tokens carry the shapes (`SOFT` 10, `TILE` 16, `HERO` 20, pill), the layout steps and the type scale; Home has a hero release, Riprendi tiles and shelves under plain titles; the mini player is a floating pill with a thin progress line above a lighter icon-and-label bar; the full player is the stage (arch and crescent, cover light from the artwork palette, wave seek, round transport around a play disc, one "Dopo" row); album, playlist and artist pages have a hero head; search, library, settings and the queue have plain titles, filter pills and soft rows without dividers. Checked only in Robolectric JVM renders with fake data and procedural covers (Roborazzi, 412x915 dp at 2.625, dark): Home, Home with the mini player, the stage, album, search, library, settings and the queue. Not checked on a device or emulator; the light and AMOLED themes, the fullscreen lyrics, playlist and artist pages, TalkBack and motion were not shot.

## D-018 (2026-12-08) New logo: R3 Kiku; replaces the lava-lamp P
Owner choice, 2026-12-08. The mark is headphones over a ribbon fringe with a swallowtail, and a closed, listening eye drawn as one winged lid stroke with two falling lashes. It is one flat colour: `#EAE9E6` on dark, `#0B0B0C` on light, `currentColor` in the mono files. The warm accent `#B5A08A` appears only on the record tittle of the "i" in the wordmark on dark. The app icon is the mark on a `#0B0B0C` tile and the Android adaptive background is `#0B0B0C`. The palette and fonts are unchanged (D-002, D-003); the wordmark is Geist SemiBold outlined.

The lava-lamp P (amber to violet gradient, bubbles) is retired; its files are archived in `design/assets/brand/directions/lava-lamp-p/`. The gradients and the violet `#1B0B3F` tile it used were outside the palette. Rules, files and sizes: `design/assets/brand/LOGO.md`. Generators: `design/tools/brand.py`, `launcher.py`, `icons.py --mark-only`.

Alternatives: R1 Katame (eye with a winged lash and a vinyl iris) and R2 Mekakure (eye hidden, a small record in its place), both rejected by the owner; R3 keeps the mark one colour and puts the vinyl in the wordmark.
Status: files, generators, desktop (`md/brand.rs`), Android (`PsytifyMark.kt`, launcher mipmaps, adaptive icon, status bar vector) and README art updated. Known weakness: below 24 px the closed lid is only a dash; the small drawing is used from 16 to 31 px. The Android build and the icon on a real launcher were not checked.

## D-019 (2026-12-09) No glows
No glows (owner, 2026-12-09): halos, coloured shadows and light pools are removed on desktop and Android; depth comes from shape, colour steps and spacing. Amends D-017.
Status: desktop done (play disc, covers, capsule, stage deck, Home and page heroes, library art, sliders; the full-screen player keeps only its blurred-cover backdrop). Android done with D-020 (2026-12-09): the stage cover light and shadow, the play-disc light, the Home hero and page-head light and shadow, the mini player's shadow and the unused ambient gradient helper are removed, and with them the `coverLight` and `coverShadow` helpers; the full-screen lyrics keep their artwork-colour backdrop. Checked in Robolectric renders only (`home`, `home_mini`, `player`, `album`, `lyrics_full`): no light or shadow around covers or controls. The generated `GLOW_*` constants in `PsytifyM3.kt` are no longer read by any screen but are still emitted by the generator.

## D-020 (2026-12-09) Hybrid transport bar
Owner choice, 2026-12-09, among three mockups (V1 dock, V2 card, V3 ribbon): V2 as the base with parts of V1 and V3. Applies on desktop and Android; no glow, no shadow, no halo anywhere (D-019). Palette and fonts unchanged (D-002, D-003).

- **Card** (V2): the Android mini player and the desktop capsule are a calm card on `surface-container-high` with `TILE` corners (no longer a pill), no shadow; the progress is a thin 2 dp line on the card's bottom edge, inset by the corner radius, played part `text-primary`, rest `border`. Every glyph of the card has one size (24 dp Android, 20 dp desktop); the cover is a `SOFT` rounded square of 44 dp so it keeps clear of the line.
- **Play** (V3): a filled pill, wider than tall, the only filled control of the transport, in a surface one step above its ground: `surface-bright` (`#343438`, the `border` value) on the card, `surface-elevated` on the black stage; its glyph is `text-primary`. Not white, so it is not the brightest thing on screen. Sizes: 56 x 40 dp in the card and the landscape full-screen lyrics on Android, 76 x 52 dp on the stages (the Android stage and full-screen lyrics, the desktop Now deck); the desktop F stage keeps its old disc height and is 1.4 times as wide.
- **Previous and next** (V1, lightened): the outline drawings of Lucide `skip-back` and `skip-forward` (new icons `skip_previous_outline`, `skip_next_outline`) in `text-secondary`, no fill at rest; targets 44 dp on desktop, 48 dp or more on Android. The Android mini player has next only (previous is the swipe and the accessibility action), as in V2.
- **Heart**: `text-primary`, filled when liked and outlined when not, on both apps (never pink, D-013).
- **Bottom navigation** (Android, V3): no pill indicator; the chosen tab has a 9 dp crescent under its label in the accent (selection is what the accent is for), with the label in `text-primary` and medium weight, so the state is not colour alone.
- Shuffle and repeat keep their quiet circles; the Android full-screen lyrics transport now lights them in the accent instead of the off-palette seed blue.

Alternatives: V1 alone (mini player and navigation as one flat sheet, filled skip glyphs), V2 alone (a white play disc), V3 alone (the progress as the sheet's edge rising into a tab around the cover); the owner chose the hybrid above.
Status: implemented on desktop (`player_bar.rs`, `now_panel.rs`, `components/icon_button.rs` `pill()` and `bright()`, `components/player_control.rs`, `components/progress.rs` `bright()`, `md/icons.rs`) and Android (`MiniPlayer.kt`, `BottomBar.kt`, `NowPlaying.kt`, `Moonlit.kt` `PlayPill`, `LightSkipButton`, `CrescentMark`, `Items.kt` `PlayerControlLayout`). Desktop checked in Xvfb screenshots at 1440x900 (the capsule with the queue panel open, the Now deck, the F stage) and 1000x760 (the capsule as the player): the pill reads as one step above the card, the skip glyphs are lighter than the pill glyph, the line sits on the card's bottom edge clear of the cover. Keyboard focus was walked with real Tab presses on the Now deck at 1440x900: the ring shows around the light previous button (a circle) and around the play pill (a pill); focus on the capsule's buttons was not shot. Android checked only in Robolectric JVM renders (412x915 dp, dark, fake data): the mini player card with the pill and the light next glyph, the crescent under «Home», the stage transport and the full-screen lyrics transport. Not checked: a device or emulator, TalkBack, the light and AMOLED themes, motion, desktop reduced motion with the new controls (nothing in them animates beyond the existing hover fade).
