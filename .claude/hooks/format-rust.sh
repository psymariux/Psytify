#!/usr/bin/env bash
# PostToolUse(Edit|Write): rustfmt the single edited .rs file. Fast, no build.
f=$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("tool_input",{}).get("file_path",""))' 2>/dev/null)
case "$f" in *.rs) [ -f "$f" ] && rustfmt --edition 2024 --quiet "$f" 2>/dev/null ;; esac
exit 0
