# Design tokens

Canonical values come from the [Design Constitution](PSYTIFY_DESIGN_CONSTITUTION.md). Code lives in `design/src/identity/` (crate `psytify-design`). **Status** is stated honestly: *Defined* means the value exists in code and is tested; *Wired* means a running screen reads it. Nothing is Wired yet.

## Colour

| Token | Hex | Rust | Status |
|---|---|---|---|
| background | `#0B0B0C` | `identity::palette::BACKGROUND` | Defined |
| surface | `#151517` | `identity::palette::SURFACE` | Defined |
| surface-elevated | `#252528` | `identity::palette::SURFACE_ELEVATED` | Defined |
| text-primary | `#EAE9E6` | `identity::palette::TEXT_PRIMARY` | Defined |
| text-secondary | `#929296` | `identity::palette::TEXT_SECONDARY` | Defined |
| border | `#343438` | `identity::palette::BORDER` | Defined |
| accent-warm | `#B5A08A` | `identity::palette::ACCENT_WARM` | Defined |

Tests: text-primary and text-secondary reach 4.5:1 on background, surface and surface-elevated; accent-warm reaches 4.5:1 on all three; surfaces step up in luminance. `border` is a decorative hairline and is not claimed to meet 3:1.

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
| metadata | Geist Mono | 11-12 (11) | 400 | `typography::METADATA` |
| numeric | Geist Mono | 11-13 (12) | 400 | `typography::NUMERIC` |
| japanese-fallback | Noto Sans JP | role's size | role's weight | `typography::JAPANESE_FALLBACK` |

Roles Defined. **Fonts are not bundled**: `design/assets/fonts` contains Inter, Poppins, Space Mono and Departure Mono, and the app renders with those. Geist and Noto Sans JP enter in restyle phase 1 after the checks in the Constitution (section 4).

## Motion

`identity::motion`: micro 100-140 (120), hover 140-180 (160), component 180-240 (210), panel 240-320 (280), page 280-380 (330), artwork 350-500 (420) ms. `Timing::resolve` and `default_for` return 0 under reduced motion. Defined, tested. The running app still uses `m3::motion` constants.

## Spacing, sizing, radii, borders

Not yet defined in `identity`. The current values live in `m3::space`, `m3::shape` and `tokens::*`. They are defined in phase 1 together with the Quiet and Balanced components, not guessed here.

## Mapping: documentation, code, application

| Concern | Documentation | Rust token | Reaches the screen through | Matches? |
|---|---|---|---|---|
| Palette | this file | `identity::palette` | not wired | No (app uses M3 scheme from seed `#8ECAE6`, optionally from the cover) |
| Type | this file | `identity::typography` | not wired | No (Poppins, Space Mono, Inter, Departure Mono) |
| Motion | this file | `identity::motion` | not wired | No (`m3::motion`) |
| Intensity | this file | `identity::intensity` | not wired | No (concept new to code) |
| Android | this file | none yet | `mobile/gen/src/m3.rs` generates `PsytifyM3.kt` from `m3` | Generator must be extended to `identity` |
| Desktop bridge | this file | none yet | `desktop/src/theme.rs` (`col`, `material`, `install_fonts`) | Must read `identity` in phase 1 |

## Remaining inconsistencies (verified in the code)

1. The default app scheme is generated from seed `#8ECAE6` and by default from the playing cover (`m3::scheme`, accent option "Dalla copertina"). The Constitution forbids artwork recolouring the whole interface.
2. `m3::glass` implements a "Liquid Glass" style (translucent panes over the cover). The Constitution rejects glass for its own sake.
3. Fonts are Poppins and Space Mono (M3) plus Inter and Departure Mono (legacy pixel). Target is Geist and Noto Sans JP.
4. Legacy pixel modules (`tokens`, `sprite`, `scale`) and `theme::material()` still map the old lime palette to M3 roles.
5. Settings offers eight accent seeds (`m3::accent`); the default must become `accent-warm`.
6. README "Design" describes the previous direction (Material 3, cover colours).
7. Older design documents in this folder are superseded but still present.
8. Outside `theme.rs`, only two files build colours directly (`desktop/src/md/tint.rs`, `desktop/src/md/tap.rs`); both to be routed through tokens.
