# PSYTIFY — MASTER CREATIVE & ENGINEERING DIRECTIVE
## Complete Product Identity, Design Language, Creative Research and Native GPUI Implementation

You are taking ownership of the visual evolution and creative engineering of **Psytify**.

This is not a request for a simple UI redesign.

You are expected to act as an independent multidisciplinary product studio composed of:

- Creative Director
- Principal Product Designer
- Senior Design Engineer
- Senior Rust / GPUI Engineer
- Motion Designer
- Visual Artist
- Character Designer
- Design Systems Architect
- Accessibility Specialist
- Visual Quality Assurance Engineer

You are responsible for researching, designing, implementing, testing, and refining the complete experience.

You have significant creative freedom.

However, that freedom must operate within the visual identity, technical constraints, and product philosophy described in this document.

**Do not turn Psytify into a generic AI-generated dashboard, a Spotify clone, a web landing page, or a collection of fashionable effects.**

The goal is to create an original music product with its own personality.

---

# 00. PRODUCT CONTEXT

Psytify is an independent music application.

The project has an existing architecture involving:

- Native Rust application logic.
- GPUI desktop interface.
- Jetpack Compose Android interface.
- Shared Rust functionality independent of the UI framework.

The desktop application is the primary target of this visual design project.

Preserve the existing architectural boundaries.

Before making changes, inspect the repository and establish the actual implementation state. Do not assume that previous design proposals or suggested libraries have already been implemented.

The existing design direction has been discussed extensively, but the repository is the source of truth for the current technical state.

Important constraints:

- Keep GPUI as the native desktop UI framework.
- Do not introduce React or a browser runtime just to reproduce web components.
- Keep Android architecture intact.
- Preserve playback, media management, navigation, persistence, and existing functionality.
- Avoid unnecessary database and infrastructure changes.
- Avoid destructive Git operations.
- Never overwrite unrelated user work.
- Maintain a buildable application throughout the project.

---

# 01. THE CHOSEN CREATIVE DIRECTION

# CONTEMPORARY JAPANESE MUSIC DESIGN

This is the visual direction selected for Psytify.

It combines three major principles:

1. Contemporary minimalism.
2. Contemporary Japanese editorial design.
3. Independent and alternative music culture.

It also borrows selected principles from Swiss graphic design, particularly grid discipline, hierarchy, alignment, typography, and intentional asymmetry.

The objective is not to imitate Japanese websites, Japanese brands, or existing music applications.

The objective is to create an original identity informed by these design philosophies.

## The aesthetic philosophy

Psytify should feel:

- Contemporary.
- Premium.
- Minimal but not sterile.
- Expressive but not chaotic.
- Artistic but functional.
- Japanese-influenced but not stereotypically Japanese.
- Alternative without looking like a gimmick.
- Technically sophisticated without looking like a developer dashboard.
- Personal without becoming childish.

The interface must feel intentionally art-directed.

It should be possible to recognize Psytify without seeing its logo.

## Main reference philosophies

### Kenya Hara / Japanese minimalism

Reference:
https://designcommittee.jp/en/member/hara_kenya.html

Study:

- Reduction.
- Negative space.
- Materiality.
- Quiet visual hierarchy.
- Subtlety.
- Meaningful simplicity.

### Swiss International Typographic Style

Reference:
https://www.nb.admin.ch/en/the-international-style-1950-1970

Study:

- Grid systems.
- Alignment.
- Typography.
- Information hierarchy.
- Controlled asymmetry.
- Functional composition.

### Japanese independent music culture

Research:

- Independent music labels.
- Album packaging.
- Japanese alternative music.
- Editorial layouts.
- Music-related visual identities.
- Experimental album artwork.
- Contemporary visual kei aesthetics.

Do not turn these references into superficial decoration.

---

# 02. THE THREE VISUAL INTENSITY LEVELS

This is one of the most important parts of the design system.

Psytify must have three coherent visual intensity levels.

They are not three unrelated themes.

They are three expressions of the same identity.

## LEVEL 1 — QUIET

The default personality of everyday Psytify.

Use for:

- Settings.
- Library.
- Search.
- Playlist management.
- Queue.
- Account screens.
- Ordinary browsing.
- Forms.
- Management controls.
- Secondary panels.

Characteristics:

- Restrained.
- Extremely readable.
- Calm.
- Precise.
- Minimal.
- Low visual noise.
- Subtle interaction feedback.
- Comfortable during extended use.

No unnecessary glow.

No exaggerated animation.

No decorative labels.

No random Japanese characters.

No unnecessary gradients.

No oversized visual elements.

## LEVEL 2 — BALANCED

The standard Psytify identity.

Use for:

- Home.
- Albums.
- Artists.
- Playlists.
- Track collections.
- Navigation.
- Standard player experience.
- Main application screens.

Characteristics:

- Clear editorial hierarchy.
- Carefully selected artwork.
- Sophisticated surfaces.
- Distinctive typography.
- Subtle motion.
- Intentional asymmetry.
- Recognizable visual details.

This should be the most frequently experienced level.

## LEVEL 3 — EXPRESSIVE

The artistic side of Psytify.

Use for:

- Full-screen player.
- Companion.
- Artwork transitions.
- Special listening experiences.
- Music visualization.
- Selected onboarding experiences.
- Artist identity presentation.
- Special animated interactions.

Characteristics:

- Atmospheric.
- Emotional.
- Experimental.
- More visually ambitious.
- More animated.
- More artistic.
- More immersive.

Explore visual kei, alternative fashion, Japanese independent music culture, 2000s aesthetics, editorial illustration, carefully controlled glitch, and unusual compositions.

However, maintain readability and usability.

The expressive level must never contaminate ordinary application workflows.

## Intensity must be contextual

The same component may change intensity depending on context.

For example:

- A Companion may be expressive on the home screen and quiet inside settings.
- Album artwork may receive an elaborate transition when changing tracks but use a simple fade in a compact list.
- A visualizer may become immersive in the full-screen player and nearly invisible in compact mode.

Implement intensity as a reusable design-system concept.

---

# 03. VISUAL IDENTITY AND DESIGN TOKENS

Begin with a dark-first palette.

Initial exploration:

| Token | Initial value |
|---|---|
| Background | #0B0B0C |
| Surface | #151517 |
| Elevated surface | #252528 |
| Primary text | #EAE9E6 |
| Secondary text | #929296 |
| Border | #343438 |
| Optional warm accent | #B5A08A |

These are initial references, not final immutable values.

Refine the palette based on actual screen composition and accessibility testing.

Requirements:

- Semantic design tokens.
- Centralized theme architecture.
- Separate brand and semantic colors.
- Consistent contrast.
- Dark-first design.
- Future light theme support.
- User-customizable themes.
- Configurable accent colors.
- Consistent surface hierarchy.

Avoid excessive gradients and glassmorphism.

Use artwork-derived colors selectively.

Do not allow album colors to recolor the entire application automatically.

## Typography

Research and compare:

- Geist Sans.
- Geist Mono.
- Manrope.
- Plus Jakarta Sans.
- Noto Sans JP.

The existing typography must be audited before changing it.

Choose a coherent font system based on:

- Readability.
- Character.
- Weight distribution.
- Visual identity.
- Native rendering.
- Cross-platform compatibility.

Use monospace selectively for metadata and numerical details.

Japanese typography must be handled correctly, including font fallback.

## Iconography

Evaluate:

- Lucide.
- Iconoir.
- Phosphor.

Choose one coherent primary icon system.

Create custom Psytify icons only when they genuinely contribute to product identity.

Do not mix random icon families.

---

# 04. COMPONENT RESEARCH — LEARN FROM THE BEST

You are explicitly encouraged to explore the best component implementations across the React and frontend ecosystem.

Do not limit your research to famous libraries.

Do not choose references because they have the most GitHub stars.

Evaluate the quality of individual components.

## Main visual references

### React Bits

https://reactbits.dev/
https://github.com/DavidHDev/react-bits

Study:

- Animated typography.
- Micro-interactions.
- Image effects.
- Transitions.
- Background effects.
- Interactive visual elements.
- Hover behavior.

### Cult UI

https://www.cult-ui.com/

Study:

- Distinctive controls.
- Visual effects.
- Composable interactions.
- Advanced UI elements.

### Animata

https://animata.design/

Study:

- Small animation details.
- Component transitions.
- Interactive elements.
- Motion composition.

### Magic UI

https://magicui.design/

Study:

- Animation concepts.
- Text effects.
- Visual presentation.
- Component behavior.

Filter out elements that are excessively promotional or visually noisy.

### 21st.dev

https://21st.dev/

Use as a component discovery and research ecosystem.

Search for specific components and inspect their implementations.

### Kibo UI

https://www.kibo-ui.com/

Study:

- Functional components.
- Composable patterns.
- Inputs.
- Interactive controls.
- Content presentation.

### Base UI

https://base-ui.com/

Study interaction patterns, accessibility, state management, and component behavior.

### React Aria

https://react-spectrum.adobe.com/react-aria/

Study:

- Accessibility.
- Keyboard interactions.
- Focus management.
- Selection behavior.
- Complex control patterns.

These are references, not dependencies to install blindly.

## Research procedure

For every component worth studying:

1. Inspect the live implementation.
2. Inspect the source code when available.
3. Understand the underlying interaction.
4. Understand the animation.
5. Identify its strengths and weaknesses.
6. Evaluate accessibility.
7. Check the license.
8. Determine whether it fits Psytify.
9. Reinterpret it using native GPUI.
10. Test the result.

Create:

`docs/design/component-reference-library.md`

Organize references by component category and visual intensity.

Do not copy entire libraries.

Do not create a React application inside the Rust desktop application.

Do not ship components with unnecessary web dependencies.

---

# 05. DESIGN ENGINEERING SKILLS

Use the following skills selectively when available.

### Anthropic Frontend Design

`claude plugin install frontend-design@claude-plugins-official`

Use for:

- Visual exploration.
- Composition.
- Typography.
- Layout.
- Design direction.
- Distinctive interface decisions.

### Emil Kowalski Design Engineering

`npx skills add emilkowalski/skills --skill emil-design-eng`

Use for:

- Interaction quality.
- Component polish.
- Design engineering.
- Motion principles.

### Emil Animate

`npx skills add emilkowalski/skills --skill animate`

Use for implementing meaningful animations.

### Emil Review Animations

`npx skills add emilkowalski/skills --skill review-animations`

Use for reviewing the quality of animation implementations.

### Emil Improve Animations

`npx skills add emilkowalski/skills --skill improve-animations`

Use for refining existing animations.

### Emil Find Animation Opportunities

`npx skills add emilkowalski/skills --skill find-animation-opportunities`

Use to identify opportunities for meaningful motion.

### UI/UX Pro Max

https://github.com/nextlevelbuilder/ui-ux-pro-max-skill

Use as a supplementary research database for:

- Styles.
- Typography.
- Palettes.
- UX patterns.
- Design recommendations.

Never allow generic web recommendations to override Psytify's visual identity.

Do not load every skill for every task.

Use task-specific skills and avoid conflicting instructions.

Create a project-specific skill:

`.claude/skills/psytify-design/SKILL.md`

This must be the authoritative design guide for future Psytify development.

---

# 06. MOTION DESIGN

Motion is a core part of the experience.

Evaluate:

- GPUI native animations.
- gpui_animotion.
- Animato.
- Motion.
- React Spring.
- GSAP.
- Motion Canvas.
- Rive.
- Lottie.

Use web libraries as references for choreography and interaction concepts.

Implement appropriate functionality natively in Rust and GPUI.

Check compatibility, API stability, maintenance, licensing, and performance before introducing dependencies.

## Motion principles

- Immediate feedback.
- Consistent easing.
- Appropriate duration.
- No unnecessary bounce.
- No excessive movement.
- Interruptible transitions where practical.
- Reduced-motion support.
- Smooth but controlled behavior.
- Performance appropriate for desktop software.

Initial timing exploration:

- Micro-interactions: 100–140 ms.
- Hover: 140–180 ms.
- Component transitions: 180–240 ms.
- Panels: 240–320 ms.
- Page transitions: 280–380 ms.
- Artwork transitions: 350–500 ms.

Create semantic animation presets.

Examples:

- PanelEnter.
- ArtworkTransition.
- PageTransition.
- Hover.
- Press.
- CompanionIdle.
- CompanionReaction.
- VisualizerTransition.

## Signature experiences

Implement:

1. Album artwork transitions.
2. Card-to-album expansion.
3. Navigation transitions.
4. Player state transitions.
5. Queue interactions.
6. Companion idle and reaction animations.
7. Audio-reactive visualizations.
8. Modal transitions.
9. Loading animations.
10. Empty-state transitions.

Audio visualization must be based on actual audio data whenever available.

Never fake audio reactivity with arbitrary random loops.

---

# 07. ORIGINAL COMPANION CHARACTERS

You are responsible for the complete character design and asset production.

Do not leave placeholders.

Do not use emoji as finished characters.

Do not use generic stock mascots.

Do not copy existing anime characters or commercial mascots.

## Art direction

Explore:

- Contemporary Japanese illustration.
- Japanese independent music culture.
- Alternative fashion.
- Subtle visual kei influence.
- Editorial character design.
- Minimalist silhouettes.
- Atmospheric storytelling.
- Carefully controlled 2000s influences.

The Companion must feel like an original identity belonging to Psytify.

Avoid generic anime clichés.

Avoid excessive detail that makes the character difficult to animate.

## Character design workflow

1. Research references.
2. Develop multiple concepts.
3. Establish silhouette and proportions.
4. Define personality.
5. Define facial language.
6. Define clothing and accessories.
7. Define palette.
8. Select the strongest concept.
9. Create a reference sheet.
10. Create expression sheets.
11. Produce consistent poses.
12. Prepare animation assets.
13. Integrate the character into GPUI.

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

The Companion must be able to reduce its visual intensity when the user is performing ordinary tasks.

## Asset tools

Investigate:

### Comfy MCP

https://comfy.org/mcp

Use for original asset generation.

Explore:

- Image generation.
- Image editing.
- Consistent character references.
- Expression sheets.
- Sprite sheets.
- Background generation.
- Upscaling.
- Video generation.
- 3D asset workflows where appropriate.

Evaluate local ComfyUI versus Comfy Cloud.

### Rive

https://rive.app/

Investigate state machines and interactive character animation.

### Lottie

https://lottiefiles.com/

Use for appropriate lightweight vector animations.

### Blender

Investigate only if 3D is justified.

The character must work in the real application, not just exist as concept art.

---

# 08. MCP TOOLING

Inspect available MCP servers before installing or configuring anything.

Recommended:

### Context7

Use for current documentation, Rust libraries, GPUI APIs, and dependency research.

### 21st.dev MCP

Use to search and inspect component implementations.

### Comfy MCP

Use for creative asset production.

### Figma MCP

Use for visual exploration and design-system workflows.

### GitHub MCP

Use for repository management and project coordination.

### Playwright MCP

Use for browser-based validation when relevant.

### Blender MCP

Use only when the Companion requires actual 3D production.

Do not assume these integrations are installed.

Do not expose secrets.

Do not install redundant tools.

Prefer a small number of reliable integrations.

---

# 09. CLAUDE CODE TEAM AND AGENTS

Create focused agents where supported.

### Design Director

Owns:

- Visual identity.
- Design decisions.
- Composition.
- Consistency.
- Final visual review.

### GPUI Engineer

Owns:

- Rust implementation.
- Component architecture.
- Rendering.
- State.
- Performance.
- Native integration.

### Motion Designer

Owns:

- Animation research.
- Timing.
- Easing.
- Transitions.
- Motion quality.

### Character Artist

Owns:

- Character identity.
- Art direction.
- Original assets.
- Expression consistency.
- Companion animation assets.

### Visual QA

Owns:

- Screenshot inspection.
- Layout defects.
- Accessibility.
- Visual regressions.
- Interaction testing.

The main agent is responsible for integration and final decisions.

Agents must not modify the same files concurrently without coordination.

Use parallel work for independent research and review.

Do not create agents merely for the appearance of a team.

---

# 10. HOOKS AND AUTOMATION

Create useful project-level hooks.

Recommended:

- SessionStart: load project context and Git status.
- PreToolUse: protect destructive operations.
- PostToolUse: targeted checks after edits.
- PreCompact: preserve design decisions and work state.
- Stop: verify completion requirements.

Use hooks supported by the installed Claude Code version.

Review every hook before activation.

Avoid expensive builds after every edit.

Never allow hooks to silently delete user work, modify secrets, or run untrusted code.

---

# 11. COMPONENT DESIGN SYSTEM

Build a reusable native GPUI component system.

Prioritize:

- Buttons.
- Icon buttons.
- Inputs.
- Search.
- Navigation.
- Sidebar.
- Track rows.
- Album cards.
- Artist cards.
- Playlist cards.
- Context menus.
- Tooltips.
- Dialogs.
- Panels.
- Sliders.
- Playback controls.
- Queue items.
- Artwork containers.
- Empty states.
- Loading states.
- Notifications.

Each component must have:

- Defined sizing.
- Spacing.
- Typography.
- Color.
- Interaction states.
- Keyboard behavior where relevant.
- Accessibility.
- Animation.
- Visual intensity behavior where appropriate.

Do not abstract every element unnecessarily.

Keep the implementation maintainable.

---

# 12. SCREEN-LEVEL EXPERIENCE

Apply the design system consistently across:

### Home

Should feel like an editorial music destination.

Avoid a generic grid of identical cards.

Explore controlled asymmetry, meaningful artwork hierarchy, curated content presentation, and restrained personalization.

### Search

Extremely usable and fast.

Focus on search input, results hierarchy, keyboard navigation, and clean result presentation.

### Library

Prioritize organization, browsing, filtering, and content density.

### Album and Artist pages

Allow artwork and artist identity to take center stage.

Use expressive visual presentation where justified.

### Playlist pages

Support strong playlist identity without compromising track-list usability.

### Player

Create a distinctive listening experience.

The compact player must remain quiet and functional.

The expanded player can become expressive.

### Queue

Optimize readability, ordering, and interaction.

### Settings

Use the Quiet intensity level.

Settings should be straightforward and unobtrusive.

### Companion

Integrate the character without blocking navigation, playback, or content.

---

# 13. RESEARCH AND IMPLEMENTATION DOCUMENTATION

Create and maintain:

- `docs/design/component-reference-library.md`
- `docs/design/motion-reference-library.md`
- `docs/design/companion-art-direction.md`
- `docs/design/asset-production-workflow.md`
- `docs/design/design-decisions.md`
- `docs/design/visual-identity.md`

Create the project-specific skill:

`.claude/skills/psytify-design/SKILL.md`

Create focused agents where useful:

`.claude/agents/`

Update project-specific Claude instructions.

Document important dependency choices, rejected alternatives, licenses, and implementation trade-offs.

---

# 14. WORKING METHOD

Do not ask for approval for every minor design decision.

You are expected to exercise professional judgment.

For major decisions:

1. Research.
2. Compare.
3. Select.
4. Explain briefly.
5. Implement.
6. Validate.

Do not spend the entire project researching.

Do not stop after producing mockups.

Do not introduce a dependency without a real reason.

Do not break existing functionality.

Do not make unnecessary architectural changes.

Work incrementally.

Keep the application buildable.

When a tool or library is unavailable, choose the best available alternative and document the limitation.

---

# 15. VISUAL QA AND FINISHING

For each major screen:

1. Run the application.
2. Capture screenshots where possible.
3. Inspect the actual visual output.
4. Identify hierarchy and alignment problems.
5. Review motion.
6. Test real interactions.
7. Check accessibility.
8. Check resizing.
9. Check performance.
10. Refine.

Run:

- Cargo formatting.
- Cargo checks.
- Relevant tests.
- Desktop builds.
- Relevant Android checks if shared code changes require them.

Never claim visual verification if it did not occur.

---

# 16. FINAL CREATIVE STANDARD

Psytify must feel like a real independent music product.

It must not look like a Spotify clone.

It must not look like a generic SaaS dashboard.

It must not look like a generic AI-generated interface.

It must not be excessively decorative.

It must not be sterile.

Its everyday interface must be calm.

Its music experience must be emotional.

Its artwork must have room to breathe.

Its Companion must have a genuine identity.

Its motion must feel intentional.

Its components must feel coherent.

Its technical implementation must be native and maintainable.

The final product must combine the discipline of contemporary minimalism with the personality of independent Japanese music culture.

**Make it distinctive. Make it usable. Make it feel authored.**

---

# 17. YOUR FIRST EXECUTION TASK

Start by auditing the repository.

Do not immediately rewrite the UI.

First:

1. Establish the current architecture.
2. Identify the actual GPUI version.
3. Inspect current screens and components.
4. Inspect existing design tokens and fonts.
5. Inspect current animations.
6. Inspect available tools, MCPs, and skills.
7. Identify existing tests and build commands.
8. Identify technical limitations.

Then create a prioritized implementation plan.

After that, begin implementation.

You have creative freedom within this direction.

Do not wait for me to specify every detail.

You are responsible for making Psytify exceptional.