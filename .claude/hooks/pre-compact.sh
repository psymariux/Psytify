#!/usr/bin/env bash
# PreCompact: snapshot work state into the checkpoint so it survives compaction.
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
f=docs/design/restyle-checkpoint.md
{
  echo; echo "## Auto snapshot $(date -u +%Y-%m-%dT%H:%MZ)"
  echo "Branch: $(git branch --show-current). Last commits:"; git log --oneline -5 | sed 's/^/- /'
  echo "Uncommitted:"; git status --short | head -20 | sed 's/^/- /'
} >> "$f" 2>/dev/null
echo "Checkpoint updated: $f. After compaction re-read it and the Constitution."
exit 0
