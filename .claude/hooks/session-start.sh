#!/usr/bin/env bash
# SessionStart: short project context. Cheap: no build.
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
echo "Psytify. Branch: $(git branch --show-current 2>/dev/null). Uncommitted files: $(git status --short 2>/dev/null | wc -l)."
echo "UI work: the authority is docs/design/PSYTIFY_DESIGN_CONSTITUTION.md."
[ -f docs/design/restyle-checkpoint.md ] && { echo "--- restyle checkpoint ---"; head -40 docs/design/restyle-checkpoint.md; }
exit 0
