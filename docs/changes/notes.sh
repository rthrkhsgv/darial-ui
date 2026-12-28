#!/usr/bin/env bash
# The text of a release: what CHANGELOG.md says about a version, and after it the same in every other language, hidden in
# comments. Only the program reads those. Usage: docs/changes/notes.sh 1.0.0
set -euo pipefail
cd "$(dirname "$0")/../.."
section() { awk -v v="$1" '/^# /{on = 0} /^## /{on = ($2 == v)} on && !/^## /' "$2"; }
items() { grep -c '^- ' || true; }

section "$1" CHANGELOG.md
want=$(section "$1" CHANGELOG.md | items)
for f in crates/core/src/lang/*.txt; do
  l=$(basename "$f" .txt)
  [ "$l" = en ] && continue
  text=$(section "$1" "docs/changes/$l.md" | tr -d '\r' | grep '[^[:space:]]' || true)
  have=$(items <<< "$text")
  [ "$have" = "$want" ] || { echo "docs/changes/$l.md: $have of $want points about $1" >&2; exit 1; }
  while IFS= read -r line; do echo "<!--$l $line-->"; done <<< "$text"
done
