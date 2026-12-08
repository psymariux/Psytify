#!/usr/bin/env bash
# PreToolUse(Bash): block destructive git and filesystem commands. Exit 2 = block, stderr goes to Claude.
cmd=$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("tool_input",{}).get("command",""))' 2>/dev/null)
block() { echo "Blocked by .claude/hooks/guard-bash.sh: $1. Ask the user first." >&2; exit 2; }
# A force flag counts only inside the `git push` command itself, not in a later command of the same line
# (`git push ... && gh api ... -f title=...` is not a force push).
push_part=$(printf '%s\n' "$cmd" | grep -oE 'git push[^;&|]*')
case "$push_part" in
  *"--force"* | *" -f"* | *" +"*) block "force push" ;;
esac
case "$cmd" in
  *"git reset --hard"*) block "hard reset" ;;
  *"git clean -f"*|*"git clean -df"*|*"git clean -fd"*) block "git clean" ;;
  *"git checkout -- ."*|*"git restore ."*) block "discarding all changes" ;;
  *"rm -rf /"*|*"rm -rf ~"*|*"rm -rf ."*|*"rm -rf *"*) block "recursive delete of a root, home or whole directory" ;;
  *".env"*">"*|*"secrets"*">"*) block "writing to a secrets file" ;;
esac
exit 0
