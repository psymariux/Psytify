# Psytify Design Constitution

**Authority.** This is the single source of truth for the visual identity of Psytify. If another document, a component library or a past conversation disagrees with it, this file wins, unless the owner has taken a later explicit decision (recorded in [`design-decisions.md`](design-decisions.md), after which this file is updated).

Creative brief that produced it: [`restyle-directive.md`](restyle-directive.md). Delivery plan: [`restyle-master-plan.md`](restyle-master-plan.md).

## 1. Identity

Official name: **Contemporary Japanese Music Design**.

It combines contemporary minimalism, contemporary Japanese editorial design, Swiss typographic discipline, Japanese independent music culture and carefully controlled alternative aesthetics, delivered as a modern native desktop product.

Philosophy: **Quiet interface. Expressive music. Original identity.**

Psytify must feel like a premium independent music product made by a real multidisciplinary studio. It is recognisable without the logo and without decorative effects.

**On the desktop the controls are where people expect them, and the drawing is Psytify's own** (owner, D-057): library at the left, page in the middle, player at the foot, so nothing has to be learnt; and everything lies on a table under one hard sun, records and all. It must not resemble a generic SaaS dashboard, a generic AI-generated interface, a cyberpunk interface, a generic anime application, a glassmorphism showcase or a developer dashboard.

**Usable and wow, together.** Every main screen passes two tests: the *3-second test* (a person knows what is playing and what to do next) and the *no-logo test* (the kaki accent, the persimmon DJ and the care in the details are its own). Wow lives in artwork, the expanded player, transitions, the visualiser and the Companion; it never delays a control action and never enters forms or settings.

**Restraint wins (D-053, D-057).** The shelf of coloured spines (D-051), its playful black version (D-052) and a window filled with a full colour (the first Meridiana) were built and rejected by the owner. When a screen could be louder or calmer, it is calmer: the window is quiet and the colour is on things.

## 2. The three intensity levels (permanent)

They are one design language in three volumes, never separate themes. Code: `psytify_design::identity::{Intensity, Surface}`.

| Level | Used for | Character |
|---|---|---|
| **Quiet** | Settings, search, library management, queue, forms, account, secondary panels, everyday browsing | Minimal, calm, precise, restrained, extremely readable, low noise, subtle motion |
| **Balanced** (default) | Home, albums, artists, playlists, main navigation, standard player | Editorial hierarchy, composed artwork, distinctive type, sophisticated surfaces, controlled asymmetry |
| **Expressive** | Full-screen player, Companion, artwork transitions, visualiser, special listening experiences, artist identity | Atmospheric, emotional, artistic, experimental, more ambitious |

Rules: context may lower a level (a Companion is Quiet inside Settings), a Quiet surface is never raised, and the Expressive level never contaminates ordinary workflows. Influences (Japanese independent music, alternative fashion, visual kei, selected 2000s aesthetics, editorial illustration, controlled glitch) are used sparingly.

## 3. Colour

**Desktop (D-057).** The window is porcelain by day and warm black lacquer by night, the same for every record; black only in *OLED*. On it lie slabs of lacquer with a lower lip and one hard shadow. Colour belongs to things: the head of a page, the primary key, what is chosen, the row that plays. It comes from ten worlds tuned by hand (`identity::world`), the house being Kaki; a cover only chooses the nearest one and never tints the interface. In full screen the world is the table itself: the whole window by day, what the lamp lights by night.

**Canonical tokens**, on phones (approved starting palette; the desktop's are in [`tokens.md`](tokens.md); contrast tested in `identity::palette`):

| Token | Hex |
|---|---|
| background | `#0B0B0C` |
| surface | `#151517` |
| surface-elevated | `#252528` |
| text-primary | `#EAE9E6` |
| text-secondary | `#929296` |
| border | `#343438` |
| accent-warm (kaki) | `#FF8552` |

- Black is structural, not an effect. Surfaces differ subtly and intentionally.
- The warm accent is restrained: selection, focus, quiet emphasis. Not everywhere.
- Status colours (error, success, warning) are independent of the palette.
- Artwork-derived colour is allowed only in regions that present artwork (player, album and artist heads, cards), never behind settings, forms or dialogs, and text keeps AA contrast.
- Gradients need a purpose. No excessive glow. No unnecessary glass.
- Code uses semantic tokens, never scattered hex values. New colours are documented with purpose and relation to the palette.
- Phones: dark first, the default accent is `accent-warm`. Desktop: day and night are equals.

## 4. Typography

**Geist Sans + Geist Mono**, with **Noto Sans JP** for Japanese glyphs and fallback; on the desktop **Gabarito** (SIL OFL) for titles and the big keys (D-057). Candidates if Geist fails the checks: Manrope, Plus Jakarta Sans.

Before changing fonts: inspect the current implementation, check GPUI rendering, licence (Geist is SIL OFL), glyph coverage, real rendering, Japanese fallback, and compare visually.

Figures are Geist Sans with tabular digits on the desktop (D-053) and Geist Mono on the phones; track numbers have no leading zero. Captions and labels are sentence-case Geist Sans, never capitals (D-050).

Roles (`identity::typography`): display 32-40/600, page title 25-28/600, section title 18-20/600, track title 14-15/500, body 14/400, secondary body, metadata 11-13/400, numeric, Japanese fallback. Values are confirmed against real GPUI rendering.

## 5. Iconography

One coherent family: **Phosphor** (D-049; it was Lucide). Regular weight for controls, fill for what is active or selected, duotone only for the DJ's moods. The files are generated by `design/tools/icons.py`, never drawn by hand. Consistent stroke and size, correct alignment, consistent hover, accessible tooltips, no mixing of families. Custom icons only for genuinely proprietary concepts.

## 6. Motion

Alive but controlled (D-054): what you touch answers, what changes is seen changing, and music moves only what belongs to it. Desktop code: `tokens::motion`; the ranges below are `identity::motion`.

| Token | Range (ms) | Default |
|---|---|---|
| micro | 100-140 | 120 |
| hover | 140-180 | 160 |
| component | 180-240 | 210 |
| panel | 240-320 | 280 |
| page | 280-380 | 330 |
| artwork | 350-500 | 420 |

Reduced-motion preferences are always respected. No bounce for its own sake. Nothing moves at rest unless music is playing. Prefer interruptible transitions. Audio-reactive visuals use real audio data, never random loops. Implement natively in Rust and GPUI; web libraries are references, not dependencies.

## 7. Components

Reuse existing Psytify components before writing new ones. A new component defines size, spacing, type, colour, states, keyboard behaviour, accessibility, animation and how it behaves at each intensity. Research references first ([`component-reference-library.md`](component-reference-library.md)), then reinterpret natively in GPUI. Never copy a library's visual identity; check licences before reusing code or assets.

## 8. Artwork presentation

**Records (D-057).** On the desktop an album is a sleeve with its record, a playlist a crate or a sleeve printed with its name, an artist one large record. A sleeve is cardboard: nearly square corners, a thin edge, a hard shadow, and the cover whole. **The solco** (D-055) is the seek line and the groove of the record: the song's own loudness, from the decoded audio. Never draw an invented shape; without a measure the line is plain.

Artwork has room to breathe. Cards and headers present it at consistent aspect ratios with intentional, not default, crops. Transitions between artworks are an Expressive moment in the player and a plain fade in compact lists. Full screen has three faces with the same controls in the same places: the turntable, the clip over the whole window, the 3D scene (loaded only while looked at). Kaki, the persimmon, is the mark (D-059, rules in `design/assets/brand/LOGO.md`) and keeps the DJ, the empty states and the errors, never the player (D-053, D-057); in the window the mark is one colour.

## 9. Companion

An original character, never a copy of a commercial one, never a generic anime mascot. Spec: [`companion-art-direction.md`](companion-art-direction.md). It respects the three intensity levels. The interface stays native GPUI; the 3D avatar may be produced and shown outside the GPUI renderer if real-time 3D inside GPUI proves unstable.

## 10. Anti-patterns

A familiar control moved or reinvented for effect; mascots on everyday controls; identical card grids everywhere; purple-blue gradients; heavy glow; glassmorphism for its own sake; random Japanese characters as decoration; emoji as finished characters; monospace everywhere; accent colour on everything; palette changes per task; new visual styles imported because a library suggests them; effects that delay a control.

## 11. Accessibility

Text meets WCAG AA (4.5:1) on every canonical surface (tested). Interactive boundaries meet 3:1 where the border is the only cue. Full keyboard operation, visible focus, accessible names and tooltips for icon buttons, reduced-motion support, nothing conveyed by colour alone, resizing without loss.

## 12. Approved references

Japanese minimalism: [Kenya Hara](https://designcommittee.jp/en/member/hara_kenya.html). Swiss style: [Swiss National Library](https://www.nb.admin.ch/en/the-international-style-1950-1970). Components: React Bits, Cult UI, Animata, Magic UI, 21st.dev, Kibo UI, Base UI, React Aria. Motion: Motion, React Spring, GSAP, Rive. Type: Vercel Geist, Manrope, Plus Jakarta Sans. Icons: Lucide, Iconoir, Phosphor. Production: Comfy, LottieFiles. Details and verdicts in the reference libraries.

## 13. Changing this document

1. State the conflict or the need and the evidence.
2. Get an explicit owner decision.
3. Record it in `design-decisions.md` (date, decision, reason, alternatives).
4. Update this file, `tokens.md` and `design/src/identity` in the same change.

Do not replace the faces, change the canonical palette or add a new visual style without a documented decision. If a request conflicts with this Constitution, explain the conflict and follow the latest explicit owner decision.

## 14. Superseded documents

These describe earlier directions and no longer govern: `docs/STYLE.md` (pointer only), `PSYTIFY_ART_DIRECTION.md`, `PSYTIFY_DESIGN_TOKENS.md`, `PSYTIFY_COMPONENT_GUIDELINES.md`, `PSYTIFY_PIXEL_ART_GUIDELINES.md`, `PSYTIFY_PIXEL_TOKENS.md`, `PSYTIFY_DESKTOP_V2.md`. The `m3` and legacy pixel modules of the design crate remain in code until screens migrate (see `tokens.md`, "Remaining inconsistencies").
