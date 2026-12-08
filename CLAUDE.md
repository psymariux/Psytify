# Psytify: instructions for Claude Code

- Any UI, theme, typography, icon, motion, component or Companion work: load the `psytify-design` skill and read `docs/design/PSYTIFY_DESIGN_CONSTITUTION.md` first. It is authoritative.
- Keep everyday screens Quiet; reserve Expressive effects for listening experiences. Use tokens from `design/src/identity`, never hex values in components.
- The interface is native GPUI (desktop) and Compose (Android). No web runtime. The 3D Companion avatar may be rendered outside GPUI if unstable.
- Do not change the canonical palette or fonts without an entry in `docs/design/design-decisions.md`.
- Project documentation is in English. Never claim a token is implemented until a screen reads it, or a visual check that did not happen.
- Before finishing Rust changes: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` for the touched crates.
- Authorship: the owner (PsyMariux) is the only author of everything in this repository and on GitHub. Commit as the owner (`git config user.name` / `user.email`, the GitHub noreply address). Never write the word "Claude" (or name any AI assistant) in commit messages and scopes, PR titles and descriptions, comments, branch names, tags or release notes: no `Co-Authored-By`, no `Claude-Session`, no "Generated with" line. Use scopes such as `tooling`, `hooks` or `agents` for changes under `.claude/`.
