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
| Component references | Read-only reference, never dependencies | React Bits, Cult UI, Animata, Magic UI, 21st.dev, Kibo UI, Smooth UI, Eldora UI, Skiper UI, Motion Primitives. For native GPUI patterns, check the gpui-component library (to verify, licence and maturity). For editorial and Japanese layout, Awwwards and Siteinspire. Everything is reinterpreted in GPUI, nothing is imported. |
| Figma | Blocked | The environment proxy denies the host. Needs an allowlist change. |
| Loop engineering | Use for the design loop | Anthropic's guide: [getting started with loops](https://claude.com/resources/articles/getting-started-with-loops). See section 6b. |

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

## 6b. Design loop (loop engineering)

Based on Anthropic's [loop engineering guide](https://claude.com/resources/articles/getting-started-with-loops) and its [harness design post](https://www.anthropic.com/research/harness-design-long-running-apps), where a generator and a separate evaluator iterate on frontend design for 5 to 15 rounds, and after each evaluation the generator either refines or pivots to a different aesthetic.

For Psytify:

- **Generator:** implements one screen or component per round against the contract below.
- **Evaluator:** a separate agent that grades from screenshots or rendered output, with explicit criteria: the 3-second test, the no-logo test, hierarchy, intensity level, accessibility, performance. Out of the box a model is a lenient QA agent, so the evaluator is given anti-patterns and a bias towards failing.
- **Contract:** before each round, generator and evaluator agree what "done" means for that screen.
- **State:** a checkpoint file per loop, so the next round resumes from it.
- **Budget:** at most 8 rounds per screen unless approved. The Anthropic post reports the full harness cost about 20 times more than a solo run, so loops are used on signature screens only (Home, expanded player, Companion), not on every component.
- **Contested choices:** a debate between sub-agents (proposals, rebuttals, a judge) logged in `design-decisions.md`.
- **Dependency:** the evaluator needs real screenshots. If the app cannot be run in the environment, the loop falls back to static mockups and code review, and says so.

## 6c. Conversational Companion (optional feature)

Decision: the Companion can converse, but only as an optional feature that is off by default.

- **Not in the Rust client.** The client stays a thin consumer. An API key must never ship in a desktop or Android app.
- **Where it lives.** The backend is not part of this repository and the client talks to one origin only, so the feature is a small set of optional endpoints under `/v1/companion/` added to `docs/BACKEND.md`, plus a standalone reference service.
- **Language: TypeScript** (Node or Bun) with the official Anthropic SDK: first-class streaming, tool use, and easy deployment as a small container or edge function. Python would also work; TypeScript wins on streaming ergonomics and on sharing types with a future web or tooling layer. Kotlin on Android only consumes the stream.
- **Transport:** server-sent events for streamed replies, reusing the existing error and `429 Retry-After` conventions.
- **Capability discovery:** the client shows the conversational Companion only if the backend advertises it. Without it the Companion stays reactive (music, touch, state animations), which needs no network.
- **Privacy:** nothing about the listener is sent unless they opt in. Context shared with the model (current track, mood) is explicit and revocable. No chat history is stored by default.
- **Persona:** short system prompt in the Companion's voice; Italian first.
- **Voice (later):** speech in and out is out of scope for the first version.

## 7. Decisions taken (2026-12-08)

| Decision | Choice |
|---|---|
| Companion production | Blender (toon shading, headless `bpy` where possible) plus code (baked clips, state machine in GPUI) |
| Companion conversation | Optional feature, TypeScript service, see 6c |
| Component references | Chosen by Claude, see section 3 |
| Loop engineering | Anthropic's guide, applied as section 6b |
| Accent | See below |

**Accent (proposal, to be validated in phase 1 with contrast tests and a side-by-side preview).**
The identity is quiet, warm, editorial, with anime moments. A bright lime reads as generic tech and sits close to existing music apps, so it is retired as a UI colour.

- **Identity accent:** warm sand `#B5A08A`, for selection, focus and quiet emphasis.
- **Signal colour:** one vermilion, close to the red of a Japanese hanko seal (starting point `#E8452C`), reserved for playing, live and the primary action. It is the single loud colour in the interface, which is what makes the Expressive level feel intentional.
- Both stay user-configurable through tokens. The logo is reviewed in phase 0 because the current brand mark uses lime.

## 7b. Still open

1. Whether to keep the lime in the logo or recolour the mark.
2. Companion character concept (silhouette, personality, outfit). Delivered as three concepts in phase 5 for choice.
3. Links to "Interface Skill", "Hellmark" and "Front-End Slice", which could not be found by name.

## 8. Risks

- Real-time 3D in GPUI may not be viable. Mitigation: baked clips first.
- Verification may be impossible in a headless container. Mitigation: say so, never claim visual checks that did not happen.
- Too many skills. Mitigation: the 6-8 cap.
- Wow effects hurting CPU and memory. Mitigation: budgets per screen and idle near-zero cost.
- Book-derived or third-party content in an AGPL repo. Mitigation: keep it local.
