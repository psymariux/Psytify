# PSYTIFY — PERMANENT DESIGN MEMORY & VISUAL IDENTITY LOCK

You must permanently establish and preserve the complete visual identity of Psytify.

This is a design-system preservation task.

I do not want you to simply remember a few aesthetic preferences in this conversation. I want you to translate every design decision into permanent, structured project documentation and implementation rules that future Claude Code sessions can understand and follow.

You are responsible for making the design identity reproducible.

The following decisions are already established and must be treated as the project's creative direction.

Do not casually replace them with another aesthetic.

---

# 1. OFFICIAL DESIGN IDENTITY

Official name:

**CONTEMPORARY JAPANESE MUSIC DESIGN**

The identity combines:

- Contemporary minimalism.
- Contemporary Japanese editorial design.
- Swiss typographic discipline.
- Japanese independent music culture.
- Carefully controlled alternative aesthetics.
- Modern native desktop design.

The fundamental philosophy:

**Quiet interface. Expressive music. Original identity.**

Psytify must feel like a premium independent music product designed by a real multidisciplinary design studio.

It must not resemble:

- Spotify.
- A generic SaaS dashboard.
- A generic AI-generated interface.
- A cyberpunk interface.
- A generic anime application.
- A glassmorphism showcase.
- A developer dashboard.

The identity must be recognizable without the logo or decorative effects.

# 2. THE THREE PERMANENT VISUAL INTENSITY LEVELS

These are official design-system concepts.

Never remove them or treat them as unrelated themes.

## QUIET

Used for everyday functionality:

- Settings.
- Search.
- Library management.
- Queue.
- Forms.
- Account screens.
- Secondary panels.
- Everyday browsing.

Characteristics:

- Minimal.
- Calm.
- Precise.
- Restrained.
- Extremely readable.
- Low visual noise.
- Subtle motion.

## BALANCED

The default Psytify identity.

Used for:

- Home.
- Albums.
- Artists.
- Playlists.
- Main navigation.
- Standard player.
- Normal browsing.

Characteristics:

- Editorial hierarchy.
- Carefully composed artwork.
- Distinctive typography.
- Sophisticated surfaces.
- Subtle visual personality.
- Controlled asymmetry.

## EXPRESSIVE

Used for:

- Full-screen player.
- Companion.
- Artwork transitions.
- Visualizer.
- Special listening experiences.
- Artist identity.
- Selected animations.

Characteristics:

- Atmospheric.
- Emotional.
- Artistic.
- Experimental.
- More visually ambitious.

Explore Japanese independent music, alternative fashion, visual kei influences, selected 2000s aesthetics, editorial illustration, and controlled experimental details.

Do not overuse these influences.

The three levels must share the same design language.

# 3. OFFICIAL COLOR FOUNDATION

Establish these as the initial canonical Psytify color tokens.

| Token | Hex |
|---|---|
| background | #0B0B0C |
| surface | #151517 |
| surface-elevated | #252528 |
| text-primary | #EAE9E6 |
| text-secondary | #929296 |
| border | #343438 |
| accent-warm | #B5A08A |

These values are the approved starting palette.

You may conduct contrast and accessibility testing and propose refinements, but do not casually change the palette.

Important rules:

- Black is structural, not an effect.
- Surfaces must have subtle, intentional differentiation.
- The warm accent must remain restrained.
- Do not use the accent everywhere.
- Semantic status colors must remain independent.
- Album artwork colors must not automatically recolor the entire interface.
- Gradients must have a clear purpose.
- Avoid excessive glow.
- Avoid unnecessary glass effects.

Create semantic tokens rather than scattering hexadecimal values throughout the code.

If additional colors are required, document their purpose and relationship to the existing palette.

# 4. OFFICIAL TYPOGRAPHY DIRECTION

The preferred typography direction is:

**Geist Sans + Geist Mono**

Additional font consideration:

- Noto Sans JP for Japanese glyphs and appropriate fallback.
- Manrope as an alternative candidate.
- Plus Jakarta Sans as an alternative candidate.

Geist is the preferred starting choice because of its contemporary, precise, and coherent Sans/Mono character.

Before changing fonts:

1. Inspect the existing font implementation.
2. Check GPUI rendering compatibility.
3. Check font licensing.
4. Verify glyph coverage.
5. Test actual text rendering.
6. Verify Japanese fallback.
7. Compare the result visually.

Do not use monospace typography everywhere.

Use Geist Mono selectively for:

- Metadata.
- Technical details.
- Numeric information.
- Timestamps.
- Small editorial labels where appropriate.

Define semantic typography tokens:

- Display.
- Page title.
- Section title.
- Track title.
- Body.
- Secondary body.
- Metadata.
- Numeric.
- Japanese fallback.

Initial sizing exploration:

| Role | Size | Weight |
|---|---:|---:|
| Hero title | 32–40 px | 600 |
| Page title | 25–28 px | 600 |
| Section title | 18–20 px | 600 |
| Track title | 14–15 px | 500 |
| Body | 14 px | 400 |
| Metadata | 11–12 px | 400 |

Adjust according to actual GPUI rendering and platform scale.

# 5. OFFICIAL ICONOGRAPHY

Preferred icon family:

**Lucide**

Alternatives:

- Iconoir.
- Phosphor.

Use one coherent primary icon system.

Rules:

- Consistent stroke weight.
- Consistent sizing.
- Correct alignment.
- Consistent hover states.
- Accessible tooltips.
- No arbitrary icon-family mixing.

Custom Psytify icons are encouraged for genuinely proprietary concepts.

# 6. MOTION IDENTITY

Motion must be subtle by default and expressive when appropriate.

The animation personality is:

- Precise.
- Smooth.
- Responsive.
- Controlled.
- Intentional.
- Never excessively playful.

Initial timing tokens:

- Micro: 100–140 ms.
- Hover: 140–180 ms.
- Component: 180–240 ms.
- Panel: 240–320 ms.
- Page: 280–380 ms.
- Artwork: 350–500 ms.

Preferred animation references:

- GPUI native animation capabilities.
- gpui_animotion.
- Animato.
- Motion.
- React Spring.
- GSAP.
- Rive.
- Lottie.

These are references and candidates, not mandatory dependencies.

Implement the best compatible solution natively in Rust and GPUI.

The application must respect reduced-motion preferences.

# 7. COMPANION IDENTITY

The Companion is an important part of Psytify's visual identity.

It must be original.

Its art direction should explore:

- Contemporary Japanese illustration.
- Alternative music culture.
- Subtle visual kei influence.
- Minimalist character design.
- Editorial illustration.
- Carefully selected 2000s aesthetics.

It must not look like a generic anime mascot.

It must not copy existing commercial characters.

Its identity, proportions, silhouette, colors, expressions, and animation states must remain consistent.

Required states:

- Idle.
- Listening.
- Thinking.
- Speaking.
- Happy.
- Focused.
- Sleeping.
- Loading.
- Error.

The Companion must respect the three visual intensity levels.

# 8. OFFICIAL RESEARCH REFERENCES

Use these references as part of the project's permanent design knowledge.

Japanese minimalism:
https://designcommittee.jp/en/member/hara_kenya.html

Swiss International Typographic Style:
https://www.nb.admin.ch/en/the-international-style-1950-1970

Component research:
https://reactbits.dev/
https://www.cult-ui.com/
https://animata.design/
https://magicui.design/
https://21st.dev/
https://www.kibo-ui.com/
https://base-ui.com/
https://react-spectrum.adobe.com/react-aria/

Motion:
https://motion.dev/
https://www.react-spring.dev/
https://gsap.com/
https://rive.app/

Typography:
https://vercel.com/font
https://fonts.google.com/specimen/Manrope
https://fonts.google.com/specimen/Plus+Jakarta+Sans

Icons:
https://lucide.dev/
https://iconoir.com/
https://phosphoricons.com/

Creative production:
https://comfy.org/mcp
https://lottiefiles.com/

Study these references and extract their best ideas.

Do not copy their entire visual identities.

Always check licenses before reusing source code or assets.

# 9. CREATE THE PERMANENT DESIGN CONSTITUTION

Create the following files in the repository.

## Primary authority

`docs/design/PSYTIFY_DESIGN_CONSTITUTION.md`

This is the single source of truth for the product's visual identity.

It must include:

- Official design direction.
- Design philosophy.
- Three visual intensity levels.
- Canonical color palette.
- Typography system.
- Iconography.
- Motion principles.
- Component conventions.
- Companion identity.
- Artwork presentation.
- Anti-patterns.
- Accessibility requirements.
- Approved references.
- Rules for proposing future changes.

## Additional files

`docs/design/tokens.md`

Canonical colors, typography, spacing, sizing, radii, borders, and motion tokens.

`docs/design/component-reference-library.md`

Research findings and approved component references.

`docs/design/motion-reference-library.md`

Animation references, techniques, and motion rules.

`docs/design/companion-art-direction.md`

Permanent Companion visual specification.

`docs/design/design-decisions.md`

Record important design decisions and their rationale.

# 10. CREATE A PERMANENT CLAUDE CODE SKILL

Create:

`.claude/skills/psytify-design/SKILL.md`

This skill must be concise enough to be loaded effectively but sufficiently detailed to preserve the identity.

It must explicitly instruct future Claude Code sessions to:

1. Read the Design Constitution before making UI changes.
2. Respect the three intensity levels.
3. Use the canonical design tokens.
4. Preserve typography and icon consistency.
5. Avoid generic AI-generated UI patterns.
6. Reuse existing Psytify components.
7. Research components when a new interaction is required.
8. Implement natively in GPUI.
9. Respect motion and accessibility rules.
10. Update documentation when an approved design decision changes.

The Design Constitution is authoritative.

The skill is the operational reminder to follow it.

# 11. MAKE THE DESIGN SYSTEM REAL

Do not leave the design identity as documentation only.

Audit the existing implementation and establish a clear mapping between:

- Documentation tokens.
- Rust theme definitions.
- Typography implementation.
- Component styles.
- Motion presets.
- Companion assets.

Where appropriate, implement centralized token definitions in the existing project architecture.

Avoid duplicate definitions.

Avoid scattered hardcoded colors.

Avoid conflicting sources of truth.

The actual application must reflect the documented identity.

# 12. PERMANENT MEMORY RULE

For every future UI task:

- Read the project design skill.
- Follow the Design Constitution.
- Preserve the chosen aesthetic.
- Prefer existing design tokens.
- Prefer existing components.
- Keep everyday screens quiet.
- Reserve expressive effects for appropriate experiences.

Do not redesign the identity on every new task.

Do not replace Geist with another font without a documented reason.

Do not change the canonical palette without a documented design decision.

Do not introduce a new visual style just because a component library suggests it.

If a future request conflicts with this Constitution, explain the conflict and follow the latest explicit user decision.

# 13. EXECUTION

Start by auditing the repository.

Then:

1. Create the Design Constitution.
2. Create the token documentation.
3. Create the project-specific skill.
4. Map the existing code to the design system.
5. Identify missing implementation pieces.
6. Implement centralized tokens where appropriate.
7. Verify that the application builds.
8. Document the result.

Do not rewrite the entire application as part of this task.

Do not modify unrelated systems.

Do not claim that a design token is implemented until it exists in the actual code.

At completion, provide:

- Files created.
- Files modified.
- Final canonical color palette.
- Final font decisions.
- Existing versus implemented design tokens.
- Remaining inconsistencies.
- How future Claude Code sessions will load and follow the design rules.

The goal is simple:

**Psytify must have a permanent, recognizable, documented, and technically implemented design identity.**
