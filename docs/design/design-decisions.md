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
