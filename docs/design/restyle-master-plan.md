# Psytify restyle: master plan

Status: draft for approval. Written 2026-12-08. The creative brief is in `restyle-directive.md`; this plan turns it into phases, tooling and decisions. Nothing here has been implemented yet.

## 0. Non-negotiable principle

**Usable AND wow, always together.** Psytify must be easy to use and must look like nothing the user has seen before.

Testable rules:

1. **3-second test (usable):** on any screen a person knows what is playing and what to do next within three seconds.
2. **No-logo test (wow):** every main screen has one distinctive gesture that no other player has.
3. **Wow budget:** the wow lives in artwork, the expanded player, transitions, the visualizer and the Companion. It never delays a control action and never enters forms or settings.
4. **Never seen before:** for each strong idea, look for an existing equivalent. If it is the same, drop or reinvent it.

## 1. Creative direction (the crossover)

Three ingredients, one identity:

- **Japanese editorial minimalism** (Kenya Hara negative space, Swiss grid discipline). See the directive.
- **Material 3, revised**: keep its structure and accessibility, replace its generic look with Japanese editorial type, spacing and surface logic.
- **Anime**: carried mainly by the Companion (toon-shaded, original character) and by Expressive moments. Never copy an existing character.

The three intensity levels (Quiet, Balanced, Expressive) stay as defined in the directive.

## 2. Verified facts that shape the plan

- **GPUI has no native 3D.** Its image path goes through a CPU sprite atlas. A zero-copy way to embed external wgpu textures exists only as an upstream proposal and a fork ([zed discussion 60572](https://github.com/zed-industries/zed/discussions/60572)). A real-time 3D Companion is therefore a spike, not a given.
- **Baked 3D works today.** Render the Companion in Blender (toon shading) to frame sequences or video clips, and play them from a state machine in GPUI. Android can reuse the same assets.
- **Blender MCP servers exist** ([ahujasid/mcp-for-blender](https://github.com/ahujasid/mcp-for-blender), [zorak1103/blender-mcp](https://github.com/zorak1103/blender-mcp) with shader nodes, keyframes and rendering, [blenderwright](https://github.com/HoldMyBeer-gg/blenderwright) with 279 tools). They run arbitrary Python inside Blender, so only on a trusted machine.
- **Superpowers, Ponytail, Caveman, Humanizer, Book to Skill and Arena exist** as public skills. Details and caveats in section 3.
- **Auto-compaction at 600k** is not confirmed. Sources are community posts and issues, they disagree, and some say the override can only lower the trigger. To be tested on the installed version in phase 0.

## 3. Toolchain (decision per tool)

| Tool | Decision | Why / caveat |
|---|---|---|
| Graphify (connected) | Use now | Impact analysis and `remember`/`recall` memory without re-reading the repo. |
| Mobbin (connected) | Use now | Mobile and player references for Android. |
| Firecrawl, TinyFish (connected) | Use now | Reference research. |
| Notion (connected) | Use now | Decisions, roadmap, change log, calendar. |
| Context7 | Ask user to connect | Current GPUI, Rust and Compose docs. |
| frontend-design, audit-suite | Ask user to enable | Base design and Emil animation, accessibility, performance skills. |
| Impeccable ([pbakaus/impeccable](https://github.com/pbakaus/impeccable)), Taste Skill ([Leonxlnx/taste-skill](https://github.com/Leonxlnx/taste-skill)) | Read, then distill | Web-oriented. Extract critique vocabulary and anti-patterns into our skill, do not install whole. |
| UI Pro Max | Read, then distill | Same. Never let it override the identity. |
| `psytify-design` skill | Create | The single authoritative guide, including section 0. |
| Humanizer ([blader/humanizer](https://github.com/blader/humanizer)) | Use for English docs and release notes only | Built on English AI-writing patterns, so it may misfire on the Italian UI copy. |
| Book to Skill ([virgiliojr94/book-to-skill](https://github.com/virgiliojr94/book-to-skill)) | Use on books the user owns | Output stays local and private. Do not commit book-derived content to this AGPL repo. |
| Caveman ([juliusbrussee/caveman](https://github.com/juliusbrussee/caveman)) | Skill only, for chat output | Never for code or docs. Skip its local proxy and account login. Its savings figures are self-reported. |
| Ponytail ([dietrichgebert/ponytail](https://github.com/dietrichgebert/ponytail)) | One level below maximum, engineering code only | A JetBrains test saw about a third of the advertised code reduction, and it never self-activates, so install method matters. Not for visual exploration, where it would suppress the wow. Level names to be read from its README. |
| Superpowers ([obra/superpowers](https://github.com/obra/superpowers)) | Engineering phases only, when needed | Enforces brainstorm, plan and TDD. Heavy. |
| Arena / debate | Build our own protocol with sub-agents | The public Arena skill pairs Claude with Codex, which is not available. Use for contested visual decisions: proposals, rebuttals, a judge, one logged decision. |
| Blender MCP | Spike in phase 5 | Prefer headless `bpy` scripts if Blender can run in the container. Otherwise ask for the user's machine. |
| Component references | Read-only reference, never dependencies | React Bits, Cult UI, Animata, Magic UI, 21st.dev, Kibo UI, plus the extra sites the user listed. Three names in the user's list are unclear and need links. |
| Figma | Blocked | The environment proxy denies the host. Needs an allowlist change. |

Rule: no more than 6-8 skills active at once, because each description costs context every turn and conflicting rules degrade results.

## 4. Memory and token strategy

1. Short `CLAUDE.md`: stable rules and section 0 only.
2. `docs/design/design-decisions.md`: dated decisions with reasons and rejected alternatives. Read on demand.
3. Graphify `remember`/`recall` for short cross-session notes.
4. One checkpoint file per phase: done, next, blocked.
5. `PreCompact` hook that saves the checkpoint.
6. Research and long reads go to sub-agents so only conclusions return to the main context.
7. Notion mirrors decisions, roadmap, change log and calendar.

## 5. Phases (each ends buildable, committed, and approved where marked)

**Phase 0: audit and decisions** (approval gate)
- Repo audit: GPUI version, screens, tokens, fonts, animation, tests, build commands.
- Check whether the app can run and be screenshotted in this container.
- Test the compaction setting.
- Write `visual-identity.md` and `design-decisions.md`; mark the three older design directions superseded.
- Create `psytify-design` skill, hooks and agent definitions.

**Phase 1: foundations** (approval gate)
- Semantic tokens in the `design/` crate, fonts (with Japanese fallback and subsetting), one icon set, motion presets, reduced-motion.
- Token codegen: Rust source of truth, Kotlin output for Android.

**Phase 2: components.** Buttons, inputs, track rows, cards, dialogs, sliders, queue items, empty and loading states, each with states and keyboard behavior.

**Phase 3: Quiet and Balanced screens.** Settings, search, library, queue, then Home, album, artist, playlist.

**Phase 4: Expressive.** Expanded player, artwork transitions, audio-reactive visualizer from real FFT data (isolated, behind a flag), Intensity Engine.

**Phase 5: Companion.** Concepts, reference sheet, expression sheet, Blender toon pipeline, baked clips, state machine, interaction. Real-time rendering only after a spike.

**Phase 6: Android alignment.** Generated tokens, same motion presets, same component names, Compose screens.

**Phase 7: QA and polish.** Screenshots where possible, accessibility, resize, performance, `cargo fmt`, `clippy`, tests, desktop build, Android checks if shared code changed.

## 6. Innovation: Intensity Engine

The three intensity levels are modulated live from context and real audio energy. During playback with no input the interface recedes (Japanese *ma*, breathing space) and the artwork takes over. In library work everything returns to Quiet. The Companion is the visible channel: it sleeps while the user works and wakes when the music changes.

Supporting ideas: kinetic and vertical (tategaki) lyrics driven by real timing; a visualizer rendered as print misregistration controlled by transients.

## 7. Open decisions

1. Accent: lime, warm `#B5A08A`, or lime only as state.
2. Companion production: Comfy, an illustrator, or Blender and code.
3. Companion "answers": reactive to music and touch, or conversational. Conversational needs a backend decision, because the app talks to a single backend address.
4. UI language: Italian text, Japanese only as targeted graphic touches.
5. Which three component sites in the user's list are meant, and where "Interface Skill", "Hellmark" and "Front-End Slice" live.
6. What "loop engineering" refers to: no such tool was created in this session. Proposal: a design loop of screenshot, critique, fix, with a fixed iteration budget, using `/loop` and hooks.

## 8. Risks

- Real-time 3D in GPUI may not be viable. Mitigation: baked clips first.
- Verification may be impossible in a headless container. Mitigation: say so, never claim visual checks that did not happen.
- Too many skills. Mitigation: the 6-8 cap.
- Wow effects hurting CPU and memory. Mitigation: budgets per screen and idle near-zero cost.
- Book-derived or third-party content in an AGPL repo. Mitigation: keep it local.
