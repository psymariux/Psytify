# Psytify Design Constitution

**Authority.** This is the single source of truth for the visual identity of Psytify. If another document, a component library or a past conversation disagrees with it, this file wins, unless the owner has taken a later explicit decision (recorded in [`design-decisions.md`](design-decisions.md), after which this file is updated).

Creative brief that produced it: [`restyle-directive.md`](restyle-directive.md). Delivery plan: [`restyle-master-plan.md`](restyle-master-plan.md). Operational reminder for the coding agent: [`.claude/skills/psytify-design/SKILL.md`](../../.claude/skills/psytify-design/SKILL.md).

## 1. Identity

Official name: **Contemporary Japanese Music Design**.

It combines contemporary minimalism, contemporary Japanese editorial design, Swiss typographic discipline, Japanese independent music culture and carefully controlled alternative aesthetics, delivered as a modern native desktop product.

Philosophy: **Quiet interface. Expressive music. Original identity.**

Psytify must feel like a premium independent music product made by a real multidisciplinary studio. It is recognisable without the logo and without decorative effects.

It must not resemble Spotify, a generic SaaS dashboard, a generic AI-generated interface, a cyberpunk interface, a generic anime application, a glassmorphism showcase or a developer dashboard.

**Usable and wow, together.** Every main screen passes two tests: the *3-second test* (a person knows what is playing and what to do next) and the *no-logo test* (it has a gesture no other player has). Wow lives in artwork, the expanded player, transitions, the visualiser and the Companion; it never delays a control action and never enters forms or settings.

## 2. The three intensity levels (permanent)

They are one design language in three volumes, never separate themes. Code: `psytify_design::identity::{Intensity, Surface}`.

| Level | Used for | Character |
|---|---|---|
| **Quiet** | Settings, search, library management, queue, forms, account, secondary panels, everyday browsing | Minimal, calm, precise, restrained, extremely readable, low noise, subtle motion |
| **Balanced** (default) | Home, albums, artists, playlists, main navigation, standard player | Editorial hierarchy, composed artwork, distinctive type, sophisticated surfaces, controlled asymmetry |
| **Expressive** | Full-screen player, Companion, artwork transitions, visualiser, special listening experiences, artist identity | Atmospheric, emotional, artistic, experimental, more ambitious |

Rules: context may lower a level (a Companion is Quiet inside Settings), a Quiet surface is never raised, and the Expressive level never contaminates ordinary workflows. Influences (Japanese independent music, alternative fashion, visual kei, selected 2000s aesthetics, editorial illustration, controlled glitch) are used sparingly.

## 3. Colour

Canonical tokens (approved starting palette; contrast tested in `identity::palette`):

| Token | Hex |
|---|---|
| background | `#0B0B0C` |
| surface | `#151517` |
| surface-elevated | `#252528` |
| text-primary | `#EAE9E6` |
| text-secondary | `#929296` |
| border | `#343438` |
| accent-warm | `#B5A08A` |

- Black is structural, not an effect. Surfaces differ subtly and intentionally.
- The warm accent is restrained: selection, focus, quiet emphasis. Not everywhere.
- Status colours (error, success, warning) are independent of the palette.
- Album artwork colours never recolour the whole interface. Artwork-derived colour is allowed only inside artwork-presenting regions (expanded player, album and artist headers). Since D-017 the playing cover may also cast a soft, low-opacity light around the desktop player stage that spills faintly behind the Home; never behind Settings, forms or dialogs, and text keeps AA contrast. Since D-042 the same holds for listening surfaces that present a mix or the year's listening: the Home's mix cards and Wrapped card, a personal mix's header and the Wrapped story take a flat field from a cover (`md::swatches`, `text-primary` at 6.5:1 or more on it); the text roles stay the palette's.
- Gradients need a purpose. No excessive glow. No unnecessary glass.
- Code uses semantic tokens, never scattered hex values. New colours are documented with purpose and relation to the palette.
- Dark first. A light theme and user-configurable accents are supported through tokens later; the default accent is `accent-warm`.

## 4. Typography

Direction: **Geist Sans + Geist Mono**, with **Noto Sans JP** for Japanese glyphs and fallback. Candidates if Geist fails the checks: Manrope, Plus Jakarta Sans.

Before changing fonts: inspect the current implementation, check GPUI rendering, licence (Geist is SIL OFL), glyph coverage, real rendering, Japanese fallback, and compare visually.

Geist Mono is only for metadata, technical details, numbers, timestamps and small editorial labels. Never monospace everywhere.

Roles (`identity::typography`): display 32-40/600, page title 25-28/600, section title 18-20/600, track title 14-15/500, body 14/400, secondary body, metadata 11-12/400, numeric, Japanese fallback. Values are confirmed against real GPUI rendering.

## 5. Iconography

One coherent family: **Lucide** (alternatives Iconoir, Phosphor). Consistent stroke and size, correct alignment, consistent hover, accessible tooltips, no mixing of families. Custom icons only for genuinely proprietary concepts.

## 6. Motion

Precise, smooth, responsive, controlled, intentional, never playful. Code: `identity::motion`.

| Token | Range (ms) | Default |
|---|---|---|
| micro | 100-140 | 120 |
| hover | 140-180 | 160 |
| component | 180-240 | 210 |
| panel | 240-320 | 280 |
| page | 280-380 | 330 |
| artwork | 350-500 | 420 |

Reduced-motion preferences are always respected. No unnecessary bounce. Prefer interruptible transitions. Audio-reactive visuals use real audio data, never random loops. Implement natively in Rust and GPUI; web libraries are references, not dependencies.

## 7. Components

Reuse existing Psytify components before writing new ones. A new component defines size, spacing, type, colour, states, keyboard behaviour, accessibility, animation and how it behaves at each intensity. Research references first ([`component-reference-library.md`](component-reference-library.md)), then reinterpret natively in GPUI. Never copy a library's visual identity; check licences before reusing code or assets.

## 8. Artwork presentation

Artwork has room to breathe. Cards and headers present it at consistent aspect ratios with intentional, not default, crops. Transitions between artworks are an Expressive moment in the player and a plain fade in compact lists. Artwork never forces the page palette.

## 9. Companion

An original character, never a copy of a commercial one, never a generic anime mascot. Spec: [`companion-art-direction.md`](companion-art-direction.md). It respects the three intensity levels. The interface stays native GPUI; the 3D avatar may be produced and shown outside the GPUI renderer if real-time 3D inside GPUI proves unstable.

## 10. Anti-patterns

Spotify-like layouts; identical card grids everywhere; purple-blue gradients; heavy glow; glassmorphism for its own sake; random Japanese characters as decoration; emoji as finished characters; monospace everywhere; accent colour on everything; palette changes per task; new visual styles imported because a library suggests them; effects that delay a control.

## 11. Accessibility

Text meets WCAG AA (4.5:1) on every canonical surface (tested). Interactive boundaries meet 3:1 where the border is the only cue. Full keyboard operation, visible focus, accessible names and tooltips for icon buttons, reduced-motion support, nothing conveyed by colour alone, resizing without loss.

## 12. Approved references

Japanese minimalism: [Kenya Hara](https://designcommittee.jp/en/member/hara_kenya.html). Swiss style: [Swiss National Library](https://www.nb.admin.ch/en/the-international-style-1950-1970). Components: React Bits, Cult UI, Animata, Magic UI, 21st.dev, Kibo UI, Base UI, React Aria. Motion: Motion, React Spring, GSAP, Rive. Type: Vercel Geist, Manrope, Plus Jakarta Sans. Icons: Lucide, Iconoir, Phosphor. Production: Comfy, LottieFiles. Details and verdicts in the reference libraries.

## 13. Changing this document

1. State the conflict or the need and the evidence.
2. Get an explicit owner decision.
3. Record it in `design-decisions.md` (date, decision, reason, alternatives).
4. Update this file, `tokens.md`, `design/src/identity` and the skill in the same change.

Do not replace Geist, change the canonical palette or add a new visual style without a documented decision. If a request conflicts with this Constitution, explain the conflict and follow the latest explicit owner decision.

## 14. Superseded documents

These describe earlier directions and no longer govern: `docs/STYLE.md` (pointer only), `PSYTIFY_ART_DIRECTION.md`, `PSYTIFY_DESIGN_TOKENS.md`, `PSYTIFY_COMPONENT_GUIDELINES.md`, `PSYTIFY_PIXEL_ART_GUIDELINES.md`, `PSYTIFY_PIXEL_TOKENS.md`, `PSYTIFY_DESKTOP_V2.md`. The `m3` and legacy pixel modules of the design crate remain in code until screens migrate (see `tokens.md`, "Remaining inconsistencies").
