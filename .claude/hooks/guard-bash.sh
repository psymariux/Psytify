#!/usr/bin/env bash
# PreToolUse(Bash): block destructive git and filesystem commands. Exit 2 = block, stderr goes to Claude.
cmd=$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("tool_input",{}).get("command",""))' 2>/dev/null)
block() { echo "Blocked by .claude/hooks/guard-bash.sh: $1. Ask the user first." >&2; exit 2; }
case "$cmd" in
  *"git push"*"--force"*|*"git push"*" -f"*) block "force push" ;;
  *"git reset --hard"*) block "hard reset" ;;
  *"git clean -f"*|*"git clean -df"*|*"git clean -fd"*) block "git clean" ;;
  *"git checkout -- ."*|*"git restore ."*) block "discarding all changes" ;;
  *"rm -rf /"*|*"rm -rf ~"*|*"rm -rf ."*|*"rm -rf *"*) block "recursive delete of a root, home or whole directory" ;;
  *".env"*">"*|*"secrets"*">"*) block "writing to a secrets file" ;;
esac
exit 0
