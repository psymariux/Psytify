#!/usr/bin/env bash
# Stop: remind (not block) when Rust files changed but formatting is off. Cheap check only.
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
if git status --short | grep -q '\.rs$'; then
  cargo fmt --all --check >/dev/null 2>&1 || echo "Reminder: cargo fmt --all is not clean." >&2
fi
exit 0
