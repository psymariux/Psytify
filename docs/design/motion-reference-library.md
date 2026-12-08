# Motion reference library

Motion is subtle by default and expressive when appropriate. Tokens: `design/src/identity/motion.rs` (see `tokens.md`).

## Rules

- Precise, smooth, responsive, controlled, intentional; never excessively playful; no unnecessary bounce.
- One easing family across the app. Prefer interruptible transitions.
- Reduced motion: `Timing::resolve(.., true)` returns 0; state still changes, without travel.
- Quiet surfaces use micro, hover and component timings only. Page and artwork timings belong to Balanced and Expressive.
- Audio-reactive visuals use real audio data. Never fake reactivity with random loops.

## Candidates (references, not dependencies)

| Candidate | Role | Status |
|---|---|---|
| GPUI native animation | Default implementation | Preferred; to be audited in phase 1 |
| gpui_animotion, Animato | Possible Rust helpers | Not evaluated; check stability, licence, maintenance first |
| Motion, React Spring, GSAP | Choreography and spring ideas | Reference only |
| Rive, Lottie | State-machine and vector animation ideas | No GPUI runtime; reference only |
| Anthropic loop engineering | Method for iterating on design with a generator and an evaluator | See `restyle-master-plan.md` section 6b |

## Signature experiences to design

Album artwork transition, card-to-album expansion, navigation, player states, queue interactions, Companion idle and reaction, audio-reactive visualisation, modals, loading, empty states.
