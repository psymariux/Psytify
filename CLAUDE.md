# Psytify: instructions for Claude Code

- Any UI, theme, typography, icon, motion, component or Companion work: load the `psytify-design` skill and read `docs/design/PSYTIFY_DESIGN_CONSTITUTION.md` first. It is authoritative.
- Keep everyday screens Quiet; reserve Expressive effects for listening experiences. Use tokens from `design/src/identity`, never hex values in components.
- The interface is native GPUI (desktop) and Compose (Android). No web runtime. The 3D Companion avatar may be rendered outside GPUI if unstable.
- Do not change the canonical palette or fonts without an entry in `docs/design/design-decisions.md`.
- Project documentation is in English. Never claim a token is implemented until a screen reads it, or a visual check that did not happen.
- Before finishing Rust changes: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` for the touched crates.
- Attribution: nothing on GitHub may name Claude. No `Co-Authored-By: Claude`, no `Claude-Session` trailer, no "Generated with Claude Code" line in commits, PR descriptions or comments. Commit as the owner (`git config user.name` / `user.email`, the GitHub noreply address), never as "Claude".
